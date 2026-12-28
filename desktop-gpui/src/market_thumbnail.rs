use gpui_kit::{Image, ImageFormat, ObjectFit};
use image::{imageops::FilterType, ImageDecoder};
use std::{io::Cursor, sync::Arc};

// 市场卡片与欢迎页分别最大显示 24 和 36 逻辑像素，为高 DPI 和界面缩放保留四倍分辨率。
const CARD_SIDE: u32 = 24 * 4;
const ICON_SIDE: u32 = 36 * 4;
const INTEGER_REDUCTION: u32 = 2;
const MAX_SOURCE_SIDE: u32 = 2048;
const DECODE_BUDGET: u64 = 32 * 1024 * 1024;

pub(crate) fn compact(source: Arc<Image>) -> Arc<Image> {
    if source.format == ImageFormat::Gif {
        return source;
    }
    thumbnail(&source.bytes, CARD_SIDE, ObjectFit::Cover).unwrap_or(source)
}

pub(crate) fn contained(source: Arc<Image>) -> Arc<Image> {
    // GIF 与 WebP 可能是动态图，交给 GPUI 按原有方式播放。
    if !matches!(source.format, ImageFormat::Png | ImageFormat::Jpeg) {
        return source;
    }
    thumbnail(&source.bytes, ICON_SIDE, ObjectFit::Contain).unwrap_or(source)
}

fn thumbnail(bytes: &[u8], side: u32, fit: ObjectFit) -> Option<Arc<Image>> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(DECODE_BUDGET);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    if width.max(height) <= side {
        return None;
    }
    let orientation = decoder.orientation().ok()?;
    let mut decoded = image::DynamicImage::from_decoder(decoder).ok()?;
    decoded.apply_orientation(orientation);
    let small = match fit {
        ObjectFit::Cover => decoded.resize_to_fill(side, side, FilterType::Triangle),
        // 大幅缩小的图标用整数区域平均，避免为整张大图分配浮点采样缓冲。
        _ if width.max(height) >= side * INTEGER_REDUCTION => decoded.thumbnail(side, side),
        _ => decoded.resize(side, side, FilterType::Triangle),
    };
    let mut output = Cursor::new(Vec::new());
    small.write_to(&mut output, image::ImageFormat::Png).ok()?;
    Some(Arc::new(Image::from_bytes(ImageFormat::Png, output.into_inner())))
}
