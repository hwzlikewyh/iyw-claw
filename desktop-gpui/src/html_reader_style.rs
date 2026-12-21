use super::*;
use gpui_kit::base::{Scrollbar, ScrollbarMode};
use gpui_kit::component::text::TextViewStyle;

const READER_WIDTH: f32 = 56.;
const WIDE_READER: f32 = 44.;
const TEXT_SIZE: f32 = 0.9375;
const BODY_LINE_HEIGHT: f32 = 1.65;
const TABLE_SIZE: f32 = 0.84375;
const TITLE_LEVELS: [f32; 4] = [1.425, 1.1875, 1.05, 1.];
const COMPACT_TITLE_LEVELS: [f32; 4] = [1.175, 1.0875, 1., 0.975];

fn typography(w: &Window, c: Colors) -> TextViewStyle {
    let rem = w.rem_size();
    let levels = if w.viewport_size().width < rem * WIDE_READER {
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
        .bg(c.muted.opacity(0.72))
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
        .table_cell(StyleRefinement::default().px_2().py_2())
}

impl Reading {
    pub(in crate::html_document::reader) fn viewport(&self, w: &Window, cx: &App) -> Div {
        let c = Colors::get(cx);
        let wide = w.viewport_size().width >= w.rem_size() * WIDE_READER;
        let page = self.content(typography(w, c), c, wide);
        let document = div()
            .id("native-reader")
            .role(Role::Document)
            .aria_label("原生 HTML 阅读")
            .size_full()
            .min_h_0()
            .bg(if wide {
                c.muted.opacity(0.45)
            } else {
                c.background
            })
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_start()
                    .justify_center()
                    .p(if wide { rems(1.25) } else { rems(0.) })
                    .child(page),
            );
        div()
            .relative()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(document)
            .child(Scrollbar::vertical(&self.scroll).mode(ScrollbarMode::Hover))
    }

    fn content(&self, style: TextViewStyle, c: Colors, wide: bool) -> Div {
        use gpui_kit::prelude::FluentBuilder;
        v_flex()
            .w_full()
            .min_w_0()
            .max_w(rems(READER_WIDTH))
            .font(crate::dialog_controls::font())
            .text_size(rems(TEXT_SIZE))
            .line_height(rems(BODY_LINE_HEIGHT))
            .text_color(c.foreground)
            .bg(c.background)
            .px(if wide { rems(2.25) } else { rems(1.) })
            .py(if wide { rems(2.) } else { rems(1.25) })
            .gap_3()
            .when(wide, |v| {
                v.border_1().border_color(c.border).rounded(rems(0.875))
            })
            .children(self.parts.iter().enumerate().map(|(index, part)| {
                match part {
                    Part::Fields(items) => dom::Field::block(index, items, c),
                    Part::Picture(image) => image.clone().into_any_element(),
                    Part::Text(state) => self
                        .text_part(state)
                        .style(style.clone())
                        .into_any_element(),
                    Part::Caption(state) => div()
                        .w_full()
                        .text_sm()
                        .line_height(rems(1.375))
                        .text_color(c.muted_fg)
                        .pb_3()
                        .child(self.text_part(state))
                        .into_any_element(),
                }
            }))
    }

    fn text_part(&self, state: &Entity<TextViewState>) -> TextView {
        let images = self.images.clone();
        TextView::new(state)
            .selectable(true)
            .link(|_, _| None)
            .image_source(move |uri| {
                images
                    .get(uri.as_ref())
                    .map(|data| ImageSource::Image(data.clone()))
                    .unwrap_or_else(|| ImageSource::Custom(Arc::new(|_, _| None)))
            })
    }
}
