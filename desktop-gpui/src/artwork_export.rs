use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) const LIMIT: &str = "文件超过本地导出限制，请减小画布或图层数。";
const PSD_LIMIT: usize = 256 * 1024 * 1024;
const SVG_LIMIT: usize = 20 * 1024 * 1024;
const PSD_EDGE: u32 = 16_384;
const PSD_PIXELS: u64 = 8192 * 8192;
const CHANNELS: usize = 4;
const FULL: u32 = 255;
const RUN_MAX: usize = 128;
const RUN_MIN: usize = 3;
const ALIGN: usize = 4;

struct Export {
    name: String,
    url: String,
    hidden: bool,
}
struct Lease(Arc<AtomicBool>);
impl Drop for Lease {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Stack {
    pub(super) fn save(&mut self, ext: &'static str, cx: &mut Context<Self>) {
        if self.export.is_some() || self.mismatch() || self.layers.len() < 2 {
            return;
        }
        let Some(size) = self.layers.first().and_then(|l| l.size) else { return };
        let items: Vec<_> = self
            .order()
            .into_iter()
            .map(|i| {
                let layer = &self.layers[i];
                Export { name: layer.name.clone(), url: layer.url.clone(), hidden: layer.hidden }
            })
            .collect();
        let api = self.api.clone();
        let prompt = cx.prompt_for_new_path(std::path::Path::new("."), Some(&format!("layers.{ext}")));
        self.notice = Some("正在导出…".into());
        self.export = Some(cx.spawn(async move |owner, cx| {
            let lease = Lease(Arc::new(AtomicBool::new(true)));
            let active = lease.0.clone();
            let status = match prompt.await {
                Ok(Ok(Some(path))) => {
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            let bytes = encode((ext, size), &items, (&api, &active))?;
                            if !active.load(Ordering::Acquire) {
                                return Err("导出已取消".into());
                            }
                            crate::message_image::write_image(&path, &bytes)
                        })
                        .await;
                    Some(result.err().unwrap_or_else(|| "文件已保存".into()))
                }
                Ok(Ok(None)) => None,
                _ => Some("无法选择保存位置。".into()),
            };
            let _ = owner.update(cx, |s, cx| {
                s.export = None;
                s.notice = status;
                cx.notify();
            });
        }));
        cx.notify();
    }
}

fn encode(
    (ext, size): (&str, (u32, u32)),
    layers: &[Export],
    (api, active): (&Service, &AtomicBool),
) -> Result<Vec<u8>, String> {
    let mut psd = if ext == "psd" { Some(Psd::new(size)?) } else { None };
    let (w, h) = size;
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">"#);
    for (i, layer) in layers.iter().enumerate() {
        if !active.load(Ordering::Acquire) {
            return Err("导出已取消".into());
        }
        let (bytes, img) = load_raster(api, &layer.url)?;
        if (img.width(), img.height()) != size {
            return Err("图层尺寸已变化，请刷新。".into());
        }
        if let Some(writer) = &mut psd {
            writer.add(layer, img.into_rgba8())?;
        } else {
            svg_layer(&mut svg, (layer, i + 1), (&bytes, size))?;
        }
    }
    if let Some(writer) = psd {
        return writer.finish();
    }
    svg.push_str("</svg>");
    if svg.len() > SVG_LIMIT {
        return Err(LIMIT.into());
    }
    Ok(svg.into_bytes())
}

fn svg_layer(
    svg: &mut String,
    (layer, index): (&Export, usize),
    (bytes, (w, h)): (&[u8], (u32, u32)),
) -> Result<(), String> {
    if svg.len() + bytes.len().div_ceil(3) * 4 > SVG_LIMIT {
        return Err(LIMIT.into());
    }
    let mime = match image::guess_format(bytes) {
        Ok(image::ImageFormat::Png) => "image/png",
        Ok(image::ImageFormat::WebP) => "image/webp",
        Ok(image::ImageFormat::Jpeg) => "image/jpeg",
        _ => return Err("图层格式不可导出。".into()),
    };
    let name: String = layer.name.chars().filter(|c| !c.is_control()).collect();
    let name = name.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;");
    let attr = if layer.hidden { r#" display="none""# } else { "" };
    svg.push_str(&format!(
        r#"<g id="layer-{index}" data-name="{name}"{attr}><image width="{w}" height="{h}" href="data:{mime};base64,"#
    ));
    STANDARD.encode_string(bytes, svg);
    svg.push_str(r#""/></g>"#);
    Ok(())
}

struct Psd {
    composite: image::RgbaImage,
    headers: Vec<u8>,
    planes: Vec<u8>,
    count: i16,
}
impl Psd {
    fn new((w, h): (u32, u32)) -> Result<Self, String> {
        if w.max(h) > PSD_EDGE || u64::from(w) * u64::from(h) > PSD_PIXELS {
            return Err(LIMIT.into());
        }
        Ok(Self { composite: image::RgbaImage::new(w, h), headers: vec![], planes: vec![], count: 0 })
    }

    fn add(&mut self, layer: &Export, image: image::RgbaImage) -> Result<(), String> {
        if !layer.hidden {
            image::imageops::overlay(&mut self.composite, &image, 0, 0);
        }
        self.count += 1;
        let header = &mut self.headers;
        header.extend([0; 8]);
        header.extend(image.height().to_be_bytes());
        header.extend(image.width().to_be_bytes());
        header.extend((CHANNELS as u16).to_be_bytes());
        for channel in 0..CHANNELS {
            let start = self.planes.len();
            write_planes(&mut self.planes, &image, Some(channel))?;
            let id = if channel == 3 { -1 } else { channel as i16 };
            header.extend(id.to_be_bytes());
            header.extend(((self.planes.len() - start) as u32).to_be_bytes());
        }
        header.extend(b"8BIMnorm");
        header.extend([255, 0, if layer.hidden { 10 } else { 8 }, 0]);
        let extra = names(&layer.name);
        header.extend((extra.len() as u32).to_be_bytes());
        header.extend(extra);
        Ok(())
    }

    fn finish(mut self) -> Result<Vec<u8>, String> {
        let mut out = Vec::from(*b"8BPS");
        out.extend(1_u16.to_be_bytes());
        out.extend([0; 6]);
        out.extend((CHANNELS as u16).to_be_bytes());
        out.extend(self.composite.height().to_be_bytes());
        out.extend(self.composite.width().to_be_bytes());
        out.extend([0, 8, 0, 3]);
        out.extend([0; 8]);
        let info = (2 + self.headers.len() + self.planes.len()).next_multiple_of(ALIGN);
        if info > PSD_LIMIT {
            return Err(LIMIT.into());
        }
        out.extend(((info + 8) as u32).to_be_bytes());
        out.extend((info as u32).to_be_bytes());
        let begin = out.len();
        out.extend((-self.count).to_be_bytes());
        out.append(&mut self.headers);
        out.append(&mut self.planes);
        drop(self.planes);
        out.resize(begin + info + 4, 0);
        write_planes(&mut out, &self.composite, None)?;
        Ok(out)
    }
}

fn names(name: &str) -> Vec<u8> {
    let mut out = vec![0; 8];
    let fallback: Vec<u8> =
        name.chars().take(255).map(|c| if c.is_ascii_graphic() || c == ' ' { c as u8 } else { b'?' }).collect();
    out.push(fallback.len() as u8);
    out.extend(fallback);
    out.resize(out.len().next_multiple_of(ALIGN), 0);
    out.extend(b"8BIMluni");
    let units: Vec<_> = name.encode_utf16().collect();
    let size = (4 + units.len() * 2).next_multiple_of(ALIGN);
    out.extend((size as u32).to_be_bytes());
    out.extend((units.len() as u32).to_be_bytes());
    for code in units {
        out.extend(code.to_be_bytes());
    }
    out.resize(out.len().next_multiple_of(ALIGN), 0);
    out
}

fn write_planes(out: &mut Vec<u8>, image: &image::RgbaImage, plane: Option<usize>) -> Result<(), String> {
    out.extend(1_u16.to_be_bytes());
    let mut slot = out.len();
    let channels = if plane.is_some() { 1 } else { CHANNELS };
    out.resize(slot + channels * image.height() as usize * 2, 0);
    let mut row = Vec::with_capacity(image.width() as usize);
    for channel in 0..channels {
        let index = plane.unwrap_or(channel);
        for pixels in image.rows() {
            row.clear();
            row.extend(pixels.map(|p| {
                if plane.is_some() || index == 3 {
                    return p[index];
                }
                let alpha = u32::from(p[3]);
                ((u32::from(p[index]) * alpha + FULL * (FULL - alpha) + FULL / 2) / FULL) as u8
            }));
            let start = out.len();
            pack(&row, out);
            if out.len() > PSD_LIMIT {
                return Err(LIMIT.into());
            }
            let size = u16::try_from(out.len() - start).map_err(|_| LIMIT)?;
            out[slot..slot + 2].copy_from_slice(&size.to_be_bytes());
            slot += 2;
        }
    }
    Ok(())
}

fn pack(row: &[u8], out: &mut Vec<u8>) {
    let repeat = |i: usize| i + RUN_MIN <= row.len() && row[i] == row[i + 1] && row[i] == row[i + 2];
    let mut i = 0;
    while i < row.len() {
        let start = i;
        let end = (start + RUN_MAX).min(row.len());
        if repeat(i) {
            while i < end && row[i] == row[start] {
                i += 1;
            }
            out.extend([(257 - (i - start)) as u8, row[start]]);
        } else {
            while i < end && !repeat(i) {
                i += 1;
            }
            out.push((i - start - 1) as u8);
            out.extend(&row[start..i]);
        }
    }
}
