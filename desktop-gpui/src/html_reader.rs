use super::*;
use gpui_kit::component::{h_flex, text::TextView};
use std::collections::HashMap;

const AUTO_LIMIT: u64 = 256 * 1024;
pub(super) const READING_LIMIT: u64 = 6 * 1024 * 1024;
const IMAGE_LIMIT: usize = 64;
// 大图逐张降采样。分别约束单张解码峰值和整份文档的工作量。
const MAX_IMAGE_PIXELS: u64 = 18_000_000;
const MAX_DOCUMENT_PIXELS: u64 = 32_000_000;

#[derive(Default)]
pub(crate) struct Content {
    pub(crate) title: Option<String>,
    parts: Vec<Section>,
    report: Option<dom::ReportStyle>,
    cover: Option<dom::Cover>,
    images: HashMap<String, Arc<Image>>,
}

enum Section {
    Html(String),
    Styled(String, Paragraph),
    Fields(Vec<dom::Field>),
    Pictures(Vec<(Figure, String)>),
    Chart(dom::Chart),
    Bars(dom::BarList),
    Table(dom::ReportTable),
    Heading(dom::Heading),
    HeaderRule,
}

#[derive(Clone, Copy)]
enum Paragraph {
    Caption,
    Callout,
    Card,
    Lead,
    Subtitle,
    Body,
    Subheading(u8),
    Meta,
    Note,
    Eyebrow,
    Title,
}

struct Figure {
    source: Arc<Image>,
    width: u32,
    height: u32,
    alt: String,
    card: bool,
    aspect: Option<f32>,
}

#[path = "html_reader_dom.rs"]
mod dom;
use dom::article;
pub(super) use dom::early_title;
#[path = "html_reader_sections.rs"]
mod sections;
pub(super) use sections::{Position, Reading, WEB_POSITION};

pub(super) fn read(source: &Source, explicit: bool) -> Result<Option<Content>, String> {
    let limit = if explicit { READING_LIMIT } else { AUTO_LIMIT };
    let Some(bytes) = source.reader_bytes(limit) else {
        return if explicit {
            Err("此文件超出原生阅读范围，请按原版预览。".into())
        } else {
            Ok(None)
        };
    };
    let content = std::str::from_utf8(bytes)
        .ok()
        .and_then(|html| article(html, explicit));
    if explicit && content.is_none() {
        return Err("此文档包含交互内容、外部资源或不支持的格式，请按原版预览。".into());
    }
    Ok(content)
}

fn inline_image(uri: &str, pixels: &mut u64) -> Option<Figure> {
    use base64::Engine;
    let (mime, data) = uri.split_once(";base64,")?;
    if !matches!(
        mime,
        "data:image/png" | "data:image/jpg" | "data:image/jpeg" | "data:image/webp"
    ) {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).ok()?;
    let image = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .ok()?;
    if !matches!(
        image.format(),
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP)
    ) {
        return None;
    }
    let (width, height) = image.into_dimensions().ok()?;
    let area = u64::from(width) * u64::from(height);
    *pixels = pixels.checked_add(area)?;
    if area == 0 || area > MAX_IMAGE_PIXELS || *pixels > MAX_DOCUMENT_PIXELS {
        return None;
    }
    Some(Figure {
        source: crate::account_data::raster_image(bytes)?,
        width,
        height,
        alt: String::new(),
        card: false,
        aspect: None,
    })
}
