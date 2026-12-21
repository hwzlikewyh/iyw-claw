use super::{Arc, Image};
use std::io::Cursor;

// 卡片图标为 24 逻辑像素，保留四倍分辨率供高 DPI 与界面缩放使用。
const ICON_SIDE: u32 = 24 * 4;
const MAX_SOURCE_SIDE: u32 = 2048;
const DECODE_BUDGET: u64 = 32 * 1024 * 1024;

pub(super) fn compact(source: Arc<Image>) -> Arc<Image> {
    if source.bytes.starts_with(b"GIF8") {
        return source;
    }
    thumbnail(&source.bytes).unwrap_or(source)
}

fn thumbnail(bytes: &[u8]) -> Option<Arc<Image>> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(DECODE_BUDGET);
    reader.limits(limits);
    let decoder = reader.into_decoder().ok()?;
    let (width, height) = image::ImageDecoder::dimensions(&decoder);
    if width.max(height) <= ICON_SIDE {
        return None;
    }
    let decoded = image::DynamicImage::from_decoder(decoder).ok()?;
    let small = decoded.resize_to_fill(ICON_SIDE, ICON_SIDE, image::imageops::FilterType::Triangle);
    let mut output = Cursor::new(Vec::new());
    small.write_to(&mut output, image::ImageFormat::Png).ok()?;
    Some(Arc::new(Image::from_bytes(gpui_kit::ImageFormat::Png, output.into_inner())))
}
