use super::*;
use gpui_kit::component::{button::Button as ActionButton, h_flex, text::TextView, Sizable};
use std::collections::HashMap;

const AUTO_LIMIT: u64 = 256 * 1024;
const READING_LIMIT: u64 = 6 * 1024 * 1024;
const IMAGE_LIMIT: usize = 64;
const MAX_DECODED_PIXELS: u64 = 18_000_000;

#[derive(Default)]
pub(crate) struct Content {
    pub(crate) title: Option<String>,
    parts: Vec<Section>,
    images: HashMap<String, Arc<Image>>,
}

enum Section {
    Html(String),
    Caption(String),
    Fields(Vec<dom::Field>),
    Picture(Figure),
}

struct Figure {
    source: Arc<Image>,
    width: u32,
    height: u32,
    alt: String,
}

#[path = "html_reader_dom.rs"]
mod dom;
use dom::article;
#[path = "html_reader_sections.rs"]
mod sections;
#[path = "html_reader_standalone.rs"]
mod standalone;
pub(super) use sections::Reading;

pub(super) fn read(source: &Source, explicit: bool) -> Result<Option<Content>, String> {
    let limit = if explicit { READING_LIMIT } else { AUTO_LIMIT };
    let Some(bytes) = source.reader_bytes(limit)? else {
        return if explicit {
            Err("此文件超出原生阅读范围，请按原版预览。".into())
        } else {
            Ok(None)
        };
    };
    let content = std::str::from_utf8(&bytes)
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
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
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
    *pixels = pixels.checked_add(u64::from(width) * u64::from(height))?;
    if width == 0 || height == 0 || *pixels > MAX_DECODED_PIXELS {
        return None;
    }
    Some(Figure {
        source: crate::account_data::raster_image(bytes)?,
        width,
        height,
        alt: String::new(),
    })
}

impl HtmlDocument {
    pub(crate) fn read_native(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.reading.is_some() || self.prefer_reading {
            return;
        }
        self.prefer_reading = true;
        self.load(w, cx);
    }

    pub(crate) fn can_read_native(&self) -> bool {
        !self.prefer_reading
            && self.reading.is_none()
            && self.entry.is_some()
            && self
                .source
                .as_ref()
                .is_some_and(|s| s.reader_available(READING_LIMIT))
    }

    pub(super) fn original_action(&self, cx: &Context<Self>) -> ActionButton {
        ActionButton::new("html-original")
            .small()
            .outline()
            .rounded_full()
            .icon(
                gpui_kit::component::Icon::from(gpui_kit::assets::IconName::FileCode).size(px(14.)),
            )
            .label("按原版预览")
            .accessibility_label("按原版预览")
            .on_click(cx.listener(|s, _, w, cx| {
                s.prefer_reading = false;
                if let Some(entry) = s.entry.clone() {
                    s.release_reader(cx);
                    s.mount(&entry, w, cx);
                } else {
                    s.load(w, cx);
                }
            }))
    }

    pub(super) fn reader_view(&self, article: &Reading, w: &Window, cx: &Context<Self>) -> Div {
        use gpui_kit::{assets::IconName, component::Icon};
        let c = Colors::get(cx);
        let controls = h_flex()
            .w_full()
            .flex_shrink_0()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(c.border)
            .child(
                Icon::from(IconName::BookOpenText)
                    .size_4()
                    .text_color(c.muted_fg),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(text("原生阅读")),
            )
            .child(self.original_action(cx));
        v_flex()
            .size_full()
            .min_h_0()
            .child(controls)
            .child(div().flex_1().min_h_0().child(article.viewport(w, cx)))
    }
}
