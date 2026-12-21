use gpui_kit::RenderImage;
use image::{AnimationDecoder, ImageDecoder};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{io::Cursor, sync::Arc, time::Duration};

pub(super) const MAX_BYTES: usize = 20 * 1024 * 1024;
const MAX_FRAMES: usize = 2000;
const MAX_PIXELS: u64 = 16_000_000;
const HEADER: usize = 13;
const FRAME_DESCRIPTOR: usize = 9;
pub(super) const INVALID: &str = "文件内容不是可读取的 GIF。";
pub(super) const LIMIT: &str = "文件大小或画布复杂度超出预览限制。";
const MIN_DELAY: u64 = 20;
const DEFAULT_DELAY: u64 = 100;

pub(super) struct Frame {
    pub image: Arc<RenderImage>,
    pub delay: Duration,
    pub index: usize,
}

pub(super) struct Decoder {
    pub bytes: Arc<Vec<u8>>,
    pub count: usize,
    pub width: u32,
    pub height: u32,
    pub requests: async_channel::Sender<Arc<AtomicUsize>>,
    pub target: Arc<AtomicUsize>,
    pub frames: async_channel::Receiver<Result<Frame, String>>,
}

fn palette(flags: u8) -> usize {
    if flags & 0x80 != 0 {
        3 << ((flags & 7) + 1)
    } else {
        0
    }
}

fn frame_count(bytes: &[u8]) -> Result<usize, String> {
    let mut offset = HEADER + palette(*bytes.get(10).ok_or(INVALID)?);
    let mut count = 0;
    while let Some(&tag) = bytes.get(offset) {
        offset += 1;
        match tag {
            0x3b if count > 0 => return Ok(count),
            0x2c => {
                count += 1;
                if count > MAX_FRAMES {
                    return Err(LIMIT.into());
                }
                let descriptor = bytes.get(offset..offset + FRAME_DESCRIPTOR).ok_or(INVALID)?;
                let width = u16::from_le_bytes([descriptor[4], descriptor[5]]);
                let height = u16::from_le_bytes([descriptor[6], descriptor[7]]);
                if u64::from(width) * u64::from(height) > MAX_PIXELS {
                    return Err(LIMIT.into());
                }
                let flags = &descriptor[FRAME_DESCRIPTOR - 1];
                offset += FRAME_DESCRIPTOR + palette(*flags) + 1;
            }
            0x21 => offset += 1,
            _ => return Err(INVALID.into()),
        }
        loop {
            let n = *bytes.get(offset).ok_or(INVALID)? as usize;
            offset += n + 1;
            if n == 0 {
                break;
            }
        }
    }
    Err(INVALID.into())
}

pub(super) fn start(bytes: Vec<u8>) -> Result<Decoder, String> {
    if bytes.len() > MAX_BYTES {
        return Err(LIMIT.into());
    }
    let count = frame_count(&bytes)?;
    let decoder = image::codecs::gif::GifDecoder::new(Cursor::new(&bytes)).map_err(|_| INVALID)?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(LIMIT.into());
    }
    drop(decoder);
    let bytes = Arc::new(bytes);
    let data = bytes.clone();
    let (requests, receiver) = async_channel::bounded(1);
    let (sender, frames) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("gpui-gif".into())
        .spawn(move || {
            if let Err(reason) = serve(&data, receiver, &sender) {
                let _ = sender.send_blocking(Err(reason));
            }
        })
        .map_err(|_| "无法启动 GIF 解码。")?;
    Ok(Decoder { bytes, count, width, height, requests, frames, target: Arc::new(AtomicUsize::new(0)) })
}

// 按需顺序解码，向前跳转时跳过中间帧，回退或循环时重置解码器。
fn serve(
    bytes: &[u8],
    requests: async_channel::Receiver<Arc<AtomicUsize>>,
    frames: &async_channel::Sender<Result<Frame, String>>,
) -> Result<(), String> {
    let open = || {
        image::codecs::gif::GifDecoder::new(Cursor::new(bytes)).map(|d| d.into_frames()).map_err(|_| INVALID.to_owned())
    };
    let mut source = open()?;
    let mut next = 0;
    while let Ok(wanted) = requests.recv_blocking() {
        // 拖动中直接改用最新位置，不等已过期的远端帧解完。
        loop {
            let target = wanted.load(Ordering::Relaxed);
            if requests.is_closed() {
                return Ok(());
            }
            if target < next {
                source = open()?;
                next = 0;
            }
            if next == target {
                break;
            }
            source.next().ok_or(INVALID)?.map_err(|_| INVALID)?;
            next += 1;
        }
        let target = next;
        let frame = source.next().ok_or(INVALID)?.map_err(|_| INVALID)?;
        next += 1;
        let (n, d) = frame.delay().numer_denom_ms();
        let millis = if n == 0 { DEFAULT_DELAY } else { u64::from(n / d).max(MIN_DELAY) };
        let mut pixels = frame.into_buffer();
        for p in pixels.pixels_mut() {
            p.0.swap(0, 2);
        }
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]));
        let display = Frame { index: target, delay: Duration::from_millis(millis), image };
        if frames.send_blocking(Ok(display)).is_err() {
            break;
        }
    }
    Ok(())
}
