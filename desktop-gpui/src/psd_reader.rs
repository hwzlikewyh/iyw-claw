use super::*;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

#[path = "psd_pixels.rs"]
mod pixels;

const FILE_LIMIT: u64 = 256 * 1024 * 1024;
const MAX_CHANNELS: usize = 56;
const MAX_EDGE: usize = 30_000;
const MAX_RECORDS: usize = 500;
const MAX_LABEL: usize = 255;
const RGB: u16 = 3;
const HIDDEN: u8 = 2;
const VERSION_INFO: u16 = 1057;
const RESOURCE_LIMIT: usize = 10_000;
const FULL: u8 = 255;
type Size = (usize, usize);

pub(crate) struct Document {
    layers: Vec<Layer>,
    pub(super) original: Saved,
}

pub(super) struct Saved {
    pub(super) size: (u32, u32),
    pub(super) pixels: Arc<RenderImage>,
    pub(super) hidden: Vec<bool>,
}

struct Record {
    rect: pixels::Rect,
    planes: Vec<(i16, usize)>,
    name: String,
    hidden: bool,
    opacity: u8,
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let (chunk, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(chunk)
    }
    fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn word(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }
    fn long(&mut self) -> Option<usize> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?) as usize)
    }
    fn section(&mut self) -> Option<Self> {
        let len = self.long()?;
        Some(Self(self.take(len)?))
    }
    fn pascal(&mut self, align: usize) -> Option<&'a [u8]> {
        let len = self.byte()? as usize;
        let name = self.take(len)?;
        self.take((len + 1).next_multiple_of(align) - len - 1)?;
        Some(name)
    }
    fn composite_flag(&mut self) -> Option<bool> {
        for _ in 0..RESOURCE_LIMIT {
            if self.0.len() < 12 || self.take(4)? != b"8BIM" {
                break;
            }
            let key = self.word()?;
            self.pascal(2)?;
            let mut section = self.section()?;
            if key == VERSION_INFO && section.long()? == 1 {
                return Some(section.byte()? != 0);
            }
            self.take(section.0.len() % 2)?;
        }
        Some(true)
    }
}

pub(crate) fn load(path: PathBuf, active: &AtomicBool) -> Option<Document> {
    let root = path.parent()?.canonicalize().ok()?;
    let path = path.canonicalize().ok()?;
    if !path.starts_with(root) {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > FILE_LIMIT {
        return None;
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(FILE_LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > FILE_LIMIT || !active.load(Ordering::Relaxed) {
        return None;
    }
    parse(Reader(&bytes), active)
}

fn parse(mut file: Reader, active: &AtomicBool) -> Option<Document> {
    if file.take(4)? != b"8BPS" || file.word()? != 1 {
        return None;
    }
    file.take(6)?;
    let channels = file.word()? as usize;
    let height = file.long()?;
    let width = file.long()?;
    if file.word()? != 8 || file.word()? != RGB || !(3..=MAX_CHANNELS).contains(&channels) {
        return None;
    }
    if width.min(height) == 0 || width.max(height) > MAX_EDGE || width * height > MAX_PIXELS as usize {
        return None;
    }
    file.section()?;
    if !file.section()?.composite_flag()? {
        return None;
    }
    let mut records = file.section()?;
    let info = records.section().and_then(|mut data| Some((data.word()? as i16, data)));
    let alpha = info.as_ref().is_some_and(|(count, _)| *count < 0);
    let size = (width, height);
    let pixels = pixels::composite(file, size, (channels, alpha, active))?;
    let layers =
        info.and_then(|(count, data)| layers(data, size, (count.unsigned_abs() as usize, active))).unwrap_or_default();
    let hidden = layers.iter().map(|layer| layer.hidden).collect();
    Some(Document { layers, original: Saved { size: (width as u32, height as u32), pixels, hidden } })
}

fn layers(mut data: Reader, size: Size, (count, active): (usize, &AtomicBool)) -> Option<Vec<Layer>> {
    if count == 0 || count > MAX_RECORDS {
        return None;
    }
    let records = (0..count).map(|_| record(&mut data, size)).collect::<Option<Vec<_>>>()?;
    let area = records.iter().map(|r| r.rect.width * r.rect.height).sum::<usize>();
    if area > 6 * 8192 * 8192 {
        return None;
    }
    let canvas = pixels::preview(size, count);
    let mut result = Vec::with_capacity(count);
    for (i, r) in records.into_iter().enumerate() {
        if !active.load(Ordering::Relaxed) {
            return None;
        }
        let pixels = pixels::layer(&mut data, &r, (&canvas, active))?;
        let name = if r.name.trim().is_empty() { format!("图层 {}", i + 1) } else { r.name };
        result.push(Layer {
            name,
            url: String::new(),
            hidden: r.hidden,
            opacity:r.opacity,
            failed: false,
            pixels: Some(pixels),
            size: Some((size.0 as u32, size.1 as u32)),
        });
    }
    Some(result)
}

// 仅承接能够还原的普通像素层。蒙版、组、混合模式等使用文件内的原始合成图。
fn record(data: &mut Reader, (w, h): Size) -> Option<Record> {
    let top = data.long()?;
    let left = data.long()?;
    let bottom = data.long()?;
    let right = data.long()?;
    if bottom <= top || right <= left || bottom > h || right > w {
        return None;
    }
    let rect = pixels::Rect { left, top, width: right - left, height: bottom - top };
    let count = data.word()?;
    if !(3..=4).contains(&count) {
        return None;
    }
    let planes = (0..count).map(|_| Some((data.word()? as i16, data.long()?))).collect::<Option<Vec<_>>>()?;
    if !(0..3).all(|c| planes.iter().any(|(id, _)| *id == c)) || data.take(8)? != b"8BIMnorm" {
        return None;
    }
    let opacity = data.byte()?;
    if data.byte()? != 0 {
        return None;
    }
    let hidden = data.byte()? & HIDDEN != 0;
    data.byte()?;
    let mut extra = data.section()?;
    if !extra.section()?.0.is_empty() {
        return None;
    }
    extra.section()?;
    let name = layer_name(extra)?;
    Some(Record { rect, planes, name, opacity, hidden })
}

fn layer_name(mut extra: Reader) -> Option<String> {
    let fallback = String::from_utf8_lossy(extra.pascal(4)?).into_owned();
    for _ in 0..MAX_RECORDS {
        if extra.0.len() < 12 || extra.take(4)? != b"8BIM" {
            break;
        }
        let tag = extra.take(4)?;
        let mut section = extra.section()?;
        if tag == b"luni" {
            let len = section.long()?.min(MAX_LABEL);
            let units = (0..len).map(|_| section.word()).collect::<Option<Vec<_>>>()?;
            return Some(String::from_utf16_lossy(&units).trim_end_matches(char::from(0)).into());
        }
        extra.take(section.0.len() % 2)?;
    }
    Some(fallback)
}

impl Document {
    pub(crate) fn mount(self, api: Service, cx: &mut App) -> AnyView {
        cx.new(|cx| {
            cx.on_release(|s: &mut Stack, cx| s.release(cx)).detach();
            let mut stack = Stack::new(api, self.layers);
            stack.saved = Some(self.original);
            stack
        })
        .into()
    }
}
