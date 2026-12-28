use super::*;
use gpui_kit::base::{ElementExt, Scrollbar, ScrollbarMode};
use gpui_kit::component::text::TextViewStyle;
use gpui_kit::prelude::FluentBuilder;

const READER_WIDTH: f32 = 56.25;
const WIDE_READER: f32 = 44.;
const TEXT_SIZE: f32 = 0.875;
const BODY_LINE_HEIGHT: f32 = 1.53125;
const TABLE_SIZE: f32 = 0.8125;
const TITLE_LEVELS: [f32; 4] = [1.425, 1.1875, 1.05, 1.];
const COMPACT_TITLE_LEVELS: [f32; 4] = [1.175, 1.0875, 1., 0.975];

const OUTER_PADDING: f32 = 1.25;
const PAGE_PADDING: f32 = 1.5;
const COMPACT_PADDING: f32 = 1.;
const PAGE_RADIUS: f32 = 0.875;
const ROW_GAP: f32 = 0.75;
const SCROLL_GUTTER: f32 = 0.9375;
#[path = "html_reader_rows.rs"]
mod rows;
#[path = "html_reader_table_view.rs"]
mod table_view;

#[derive(Clone, Copy)]
pub(super) struct Layout {
    wide: bool,
    inner: f32,
    rem: Pixels,
    scale: f32,
}

impl Layout {
    pub(super) fn gallery_columns(&self, count: usize) -> usize {
        const MIN_TILE: f32 = 8.;
        let fit = ((self.inner + 0.875) / (MIN_TILE + 0.875)).floor() as usize;
        count.min(fit).max(1)
    }

    pub(super) fn content_width(&self) -> f32 {
        self.inner
    }

    fn changed(&self, other: &Self) -> bool {
        self.wide != other.wide
            || (self.inner - other.inner).abs() > f32::EPSILON
            || self.scale != other.scale
            || self.rem != other.rem
    }

    pub(super) fn new(width: Pixels, w: &Window, report: Option<dom::ReportStyle>) -> Self {
        let rem = w.rem_size();
        let width = f32::from(width) / f32::from(rem);
        let wide = width >= WIDE_READER;
        let inner = if let Some(style) = report.filter(|_| wide) {
            (width - SCROLL_GUTTER).min(style.width) - 2. * style.inset
        } else if wide {
            (width - OUTER_PADDING * 2.).min(READER_WIDTH) - PAGE_PADDING * 2. - 2. / f32::from(rem)
        } else {
            width - COMPACT_PADDING * 2.
        };
        Self {
            wide,
            inner,
            rem,
            scale: w.scale_factor(),
        }
    }
}

fn typography(layout: Layout, c: Colors) -> TextViewStyle {
    let rem = layout.rem;
    let levels = if !layout.wide {
        COMPACT_TITLE_LEVELS
    } else {
        TITLE_LEVELS
    };
    let mut table = StyleRefinement::default()
        .text_size(rems(TABLE_SIZE))
        .line_height(rems(1.35))
        .rounded(rems(0.625))
        .border_color(c.border);
    table.overflow.x = Some(Overflow::Scroll);
    let head = StyleRefinement::default()
        .bg(c.muted.opacity(0.45))
        .text_size(rems(0.75))
        .text_color(c.foreground)
        .font_weight(FontWeight::MEDIUM);
    TextViewStyle::default()
        .paragraph_gap(rems(0.875))
        .heading_font_size(move |level, _| {
            let index = usize::from(level.saturating_sub(1)).min(levels.len() - 1);
            rem * levels[index]
        })
        .table(table)
        .table_head(head)
        .table_cell(StyleRefinement::default().px(rems(0.625)).py(rems(0.5625)))
}

impl Reading {
    pub(in crate::html_document) fn viewport(
        &self,
        (generation, locating): (u64, bool),
        cx: &Context<HtmlDocument>,
    ) -> Div {
        let c = Colors::get(cx);
        let c = self.report.map_or(c, |style| style.colors(c));
        let layout = self.layout;
        let style = typography(layout, c);
        let owner = cx.entity();
        let rows = list(self.scroll.clone(), move |index, w, cx| {
            let state = owner.read(cx);
            let Some(article) = &state.reading else {
                return div().into_any_element();
            };
            article.row(index, (&style, c), w).into_any_element()
        })
        .size_full();
        let target = cx.weak_entity();
        let document = div()
            .id("native-reader")
            .role(Role::Document)
            .aria_label("原生 HTML 阅读")
            .relative()
            .size_full()
            .min_h_0()
            .bg(if layout.wide && self.report.is_none() {
                c.muted.opacity(0.45)
            } else {
                c.background
            })
            .child(rows)
            .on_prepaint(move |bounds, w, cx| {
                w.defer(cx, move |w, cx| {
                    let _ = target.update(cx, |s, cx| {
                        if s.generation == generation && s.shown() {
                            s.sync_reader(bounds.size.width, w, cx);
                        }
                    });
                });
            });
        self.with_scrollbar((document, locating), cx)
    }

    fn with_scrollbar(&self, (document, locating): (Stateful<Div>, bool), cx: &App) -> Div {
        div()
            .relative()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(document.when(locating, |v| v.opacity(0.)))
            .when(locating, |v| {
                v.child(
                    div()
                        .absolute()
                        .inset_0()
                        .size_full()
                        .child(crate::native_text_preview::loading("正在定位阅读位置", cx)),
                )
            })
            .when(!locating, |v| {
                v.child(Scrollbar::vertical(&self.scroll).mode(ScrollbarMode::Hover))
            })
    }

    fn row(&self, index: usize, (style, c): (&TextViewStyle, Colors), w: &Window) -> Div {
        let first = index == 0;
        let cover = self.cover.filter(|cover| index < cover.end);
        let c = cover.map_or(c, |paper| paper.surface(c));
        let last = index + 1 == self.parts.len();
        let wide = self.layout.wide;
        let report = self.report.filter(|_| wide);
        let framed = wide && report.is_none();
        let padding = if wide { PAGE_PADDING } else { COMPACT_PADDING };
        let inset = report.map_or(padding, |r| r.inset);
        let content = div()
            .id(("reader-section", index))
            .w_full()
            .min_w_0()
            .max_w(rems(report.map_or(READER_WIDTH, |r| r.width)))
            .font(crate::dialog_controls::font())
            .text_size(rems(TEXT_SIZE))
            .line_height(rems(BODY_LINE_HEIGHT))
            .text_color(c.foreground)
            .bg(c.background)
            .px(rems(inset))
            .pt(self.row_gap(index))
            .when(cover.is_some() && wide, |v| v.px(rems(4.25)))
            .when(cover.is_some_and(|section| section.end == index + 1), |v| {
                v.pb(rems(3.))
            })
            .when(last, |v| v.pb(rems(if wide { 2. } else { 1.25 })))
            .when(framed, |v| v.border_l_1().border_r_1().border_color(c.border))
            .when(framed && first, |v| v.border_t_1().rounded_t(rems(PAGE_RADIUS)))
            .when(framed && last, |v| v.border_b_1().rounded_b(rems(PAGE_RADIUS)))
            .child(self.section(index, (style, c), w));
        h_flex()
            .w_full()
            .min_w_0()
            .items_start()
            .justify_center()
            .when(framed, |v| v.px(rems(OUTER_PADDING)))
            .when(framed && first, |v| v.pt(rems(OUTER_PADDING)))
            .when(framed && last, |v| v.pb(rems(OUTER_PADDING)))
            .when(report.is_some(), |v| v.pr(rems(SCROLL_GUTTER)))
            .child(content)
    }

    fn section(&self, index: usize, (style, c): (&TextViewStyle, Colors), w: &Window) -> AnyElement {
        match &self.parts[index] {
            Part::Fields(items) => dom::Field::block(index, items, (c, self.layout.inner, w)),
            Part::Pictures(items) => self.picture_row(items, w, c).into_any_element(),
            Part::Bars(group) => group.render(c, !self.layout.wide).into_any_element(),
            Part::Chart(chart) => chart.render(c, !self.layout.wide).into_any_element(),
            Part::Table(table, scroll) => table.view((scroll, self.layout.inner), c).into_any_element(),
            Part::HeaderRule if self.cover.is_some_and(|cover| index < cover.end) => {
                div().w(rems(4.125)).h(px(3.)).bg(c.primary).into_any_element()
            }
            Part::HeaderRule => div().w_full().h(px(2.)).bg(c.foreground).into_any_element(),
            Part::Heading(heading) => heading.view(c).into_any_element(),
            Part::Text(state) => self.text_part(state).style(style.clone()).into_any_element(),
            Part::Styled(state, kind) => rows::paragraph(*kind, c, (self.layout.wide, self.report))
                .child(self.text_part(state))
                .into_any_element(),
        }
    }

    fn text_part(&self, state: &Entity<TextViewState>) -> TextView {
        let images = self.images.clone();
        TextView::new(state)
            .selectable(true)
            .on_link_click(|href, _, _, cx| {
                if let Some(link) = dom::web_link(href) {
                    cx.open_url(link.as_str());
                }
            })
            .link_tooltip(|href, w, cx| gpui_kit::component::tooltip::Tooltip::new(href.clone()).build(w, cx))
            .image_source(move |uri| {
                images
                    .get(uri.as_ref())
                    .map(|data| ImageSource::Image(data.clone()))
                    .unwrap_or_else(|| ImageSource::Custom(Arc::new(|_, _| None)))
            })
    }
}

impl HtmlDocument {
    fn sync_reader(&mut self, width: Pixels, w: &Window, cx: &mut Context<Self>) {
        let Some(article) = self.reading.as_mut() else {
            return;
        };
        let layout = Layout::new(width, w, article.report);
        let reflow = article.layout.changed(&layout);
        article.layout = layout;
        if reflow {
            article.initial_position = None;
            article.scroll.remeasure();
            cx.notify();
            return;
        }
        if self.resume.is_some() && article.parts.iter().all(|part| part.ready(cx)) {
            if let Some(position) = self.resume.take() {
                article.restore(position);
                cx.notify();
                return;
            }
        }
        if w.is_visible() {
            article.sync_pictures(self.generation, w, cx);
        }
    }
}
