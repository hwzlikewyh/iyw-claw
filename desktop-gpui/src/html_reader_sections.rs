use super::*;
use gpui_kit::prelude::FluentBuilder;
#[path = "html_reader_position.rs"]
mod position;
#[path = "html_reader_thumbnails.rs"]
mod thumbnails;
pub(in crate::html_document) use position::{Position, WEB_POSITION};

#[path = "html_reader_style.rs"]
mod style;

const MAX_FIGURE_HEIGHT: f32 = 34.;
const OVERSCAN: f32 = 96.;

pub(crate) struct Reading {
    parts: Rc<Vec<Part>>,
    picture_rows: Vec<usize>,
    initial_position: Option<(Position, Pixels)>,
    thumbnails: thumbnails::Thumbnails,
    scroll: ListState,
    layout: style::Layout,
    report: Option<dom::ReportStyle>,
    cover: Option<dom::Cover>,
    images: Arc<HashMap<String, Arc<Image>>>,
}

enum Part {
    Text(Entity<TextViewState>),
    Styled(Entity<TextViewState>, Paragraph),
    Fields(Vec<dom::Field>),
    Pictures(Vec<Picture>),
    Chart(dom::Chart),
    Bars(dom::BarList),
    Table(dom::ReportTable, ScrollHandle),
    Heading(dom::Heading),
    HeaderRule,
}

struct Picture {
    source: Arc<Image>,
    ratio: f32,
    width: f32,
    label: SharedString,
    card: bool,
    caption: Option<Entity<TextViewState>>,
}

impl Content {
    pub(in crate::html_document) fn mount(self, w: &Window, cx: &mut Context<HtmlDocument>) -> Reading {
        let parts = Rc::new(
            self.parts
                .into_iter()
                .map(|part| match part {
                    Section::Html(html) => Part::Text(text_state(html, cx)),
                    Section::Fields(items) => Part::Fields(items),
                    Section::Styled(html, kind) => Part::Styled(text_state(html, cx), kind),
                    Section::Heading(heading) => Part::Heading(heading),
                    Section::HeaderRule => Part::HeaderRule,
                    Section::Chart(chart) => Part::Chart(chart),
                    Section::Bars(group) => Part::Bars(group),
                    Section::Table(table) => Part::Table(table, ScrollHandle::new()),
                    Section::Pictures(items) => Part::Pictures(
                        items
                            .into_iter()
                            .map(|(img, cap)| Picture::new(img, cap, cx))
                            .collect(),
                    ),
                })
                .collect::<Vec<_>>(),
        );
        let scroll = layout_state(&parts);
        let picture_rows = parts
            .iter()
            .enumerate()
            .filter_map(|(index, part)| matches!(part, Part::Pictures(_)).then_some(index))
            .collect();
        Reading {
            parts,
            scroll,
            picture_rows,
            initial_position: None,
            thumbnails: Default::default(),
            layout: style::Layout::new(w.viewport_size().width, w, self.report),
            report: self.report,
            cover: self.cover,
            images: Arc::new(self.images),
        }
    }
}

fn layout_state(parts: &Rc<Vec<Part>>) -> ListState {
    let scroll = ListState::new(parts.len(), ListAlignment::Top, px(OVERSCAN)).measure_all();
    let measuring = parts.clone();
    scroll.set_item_measurement_readiness(move |i, cx| measuring[i].ready(cx));
    scroll
}

impl Part {
    fn ready(&self, cx: &App) -> bool {
        match self {
            Self::Text(state) | Self::Styled(state, _) => !state.read(cx).is_parsing(),
            Self::Pictures(items) => items
                .iter()
                .all(|p| p.caption.as_ref().is_none_or(|v| !v.read(cx).is_parsing())),
            _ => true,
        }
    }
}

fn text_state(html: String, cx: &mut Context<HtmlDocument>) -> Entity<TextViewState> {
    let state = cx.new(|cx| TextViewState::html(&html, cx));
    if state.read(cx).is_parsing() {
        // 离屏段落不会主动请求重绘，异步解析结束后补上实际高度。
        let mut waiting = true;
        cx.observe(&state, move |_, state, cx| {
            if waiting && !state.read(cx).is_parsing() {
                waiting = false;
                cx.notify();
            }
        })
        .detach();
    }
    state
}

impl Reading {
    pub(super) fn release(mut self, cx: &mut App) {
        for image in self.images.values() {
            ImageSource::Image(image.clone()).remove_asset(cx);
        }
        self.thumbnails.clear(cx);
    }
}

impl HtmlDocument {
    pub(in crate::html_document) fn release_reader(&mut self, cx: &mut App) {
        if let Some(article) = self.reading.take() {
            article.release(cx);
        }
    }

    pub(in crate::html_document) fn hide_pictures(&mut self, cx: &mut App) {
        if let Some(article) = &mut self.reading {
            article.thumbnails.clear(cx);
        }
    }
}

impl Picture {
    fn new(image: Figure, caption: String, cx: &mut Context<HtmlDocument>) -> Self {
        let label = if image.alt.is_empty() {
            "文档插图".into()
        } else {
            format!("文档插图 · {}", image.alt).into()
        };
        Self {
            source: image.source,
            card: image.card,
            ratio: image.aspect.unwrap_or(image.width as f32 / image.height as f32),
            width: image.width as f32,
            caption: (!caption.trim().is_empty()).then(|| text_state(caption, cx)),
            label,
        }
    }

    fn element(&self, window: &Window, (c, cache): (Colors, &thumbnails::Thumbnails)) -> Div {
        let max_width = px(self.width).min(window.rem_size() * (MAX_FIGURE_HEIGHT * self.ratio));
        let image = div()
            .id("native-figure-image")
            .role(Role::Image)
            .aria_label(self.label.clone())
            .relative()
            .w_full()
            .max_w(max_width)
            .when(!self.card, |v| v.aspect_ratio(self.ratio))
            .when(self.card, |v| v.h(rems(12.25)))
            .bg(c.muted.opacity(0.5))
            .border_1()
            .border_color(c.border)
            .rounded(rems(0.5))
            .overflow_hidden();
        let image = match cache.image(self.source.id()) {
            Some(Some(render)) => image.child(
                img(render.clone())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(rems(0.5))
                    .object_fit(ObjectFit::Contain),
            ),
            Some(None) => image
                .flex()
                .items_center()
                .justify_center()
                .child(div().text_xs().text_color(c.muted_fg).child("插图加载失败")),
            None => image,
        };
        h_flex().w_full().justify_center().child(image)
    }
}
