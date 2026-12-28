use super::*;
use dom::{Column, ReportCell, ReportTable};
use gpui_kit::base::{ScrollableMask, Scrollbar, ScrollbarMode, SelectableText, Table, TableRow};
use gpui_kit::prelude::FluentBuilder;

const BASE_REM: f32 = 16.;
const TABLE_FONT: f32 = 0.8125;
const CELL_LINE: f32 = 1.3;
const HEADER_FONT: f32 = 0.75;
const BADGE_FONT: f32 = 0.6875;
const BADGE_PADDING: f32 = 0.4375;

fn column_widths(columns: &[Column], available: f32) -> Vec<f32> {
    let mut widths: Vec<f32> = columns
        .iter()
        .map(|col| col.width.unwrap_or(col.minimum))
        .collect();
    let weight = columns
        .iter()
        .filter(|col| col.width.is_none())
        .map(|col| col.weight)
        .sum::<f32>();
    let spare = (available - widths.iter().sum::<f32>()).max(0.);
    if weight == 0. {
        let extra = spare / widths.len() as f32;
        for width in &mut widths {
            *width += extra;
        }
        return widths;
    }
    for (width, column) in widths.iter_mut().zip(columns) {
        if column.width.is_some() {
            continue;
        }
        *width += spare * column.weight / weight;
    }
    widths
}

impl ReportTable {
    pub(super) fn view(&self, (scroll, inner): (&ScrollHandle, f32), c: Colors) -> Div {
        let widths = column_widths(&self.columns, inner * BASE_REM);
        let total = widths.iter().sum::<f32>() / BASE_REM;
        let body = Table::new("report-table")
            .row_count(self.rows.len())
            .column_count(widths.len())
            .flex()
            .flex_col()
            .w(rems(total))
            .flex_shrink_0()
            .bg(c.panel)
            .children(
                self.rows
                    .iter()
                    .enumerate()
                    .map(|(i, cells)| table_row(i, (cells, &widths), c)),
            );
        let scroller = div()
            .relative()
            .w_full()
            .min_w_0()
            .child(
                div()
                    .id("reader-table-viewport")
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .track_scroll(scroll)
                    .child(body),
            )
            .child(ScrollableMask::new(Axis::Horizontal, scroll).id("reader-table-wheel"))
            .child(Scrollbar::horizontal(scroll).mode(ScrollbarMode::Hover));
        v_flex()
            .min_w_0()
            .w_full()
            .gap_2()
            .children(self.caption.iter().map(|caption| {
                div()
                    .id("reader-table-title")
                    .role(Role::Group)
                    .aria_label(caption.clone())
                    .text_xs()
                    .line_height(rems(1.25))
                    .text_color(c.muted_fg)
                    .child(SelectableText::new("table-heading", caption.clone()).in_paint_order())
            }))
            .child(scroller)
    }
}

fn table_row(i: usize, (cells, widths): (&[ReportCell], &[f32]), c: Colors) -> TableRow {
    let header = cells.iter().all(|s| s.header);
    TableRow::new(("reader-tr", i), i + 1)
        .flex()
        .flex_row()
        .w_full()
        .items_start()
        .border_b_1()
        .border_color(if header {
            c.foreground.opacity(0.24)
        } else {
            c.border
        })
        .when(header, |v| v.items_end().bg(c.muted.opacity(0.25)))
        .when(!header, |v| v.hover(move |s| s.bg(c.muted.opacity(0.25))))
        .children(
            cells
                .iter()
                .enumerate()
                .map(|(col, cell)| cell.cell(col, (widths[col], c))),
        )
}

impl ReportCell {
    fn value_view(&self, c: Colors) -> Div {
        let text = SelectableText::new("cell-value", self.value.clone())
            .in_paint_order()
            .highlights(self.highlights(c));
        div()
            .min_w_0()
            .when(self.badge.is_none(), |v| v.w_full().whitespace_normal())
            .when_some(self.badge, |v, color| {
                let foreground = c.foreground.blend(color.opacity(if c.dark { 0.78 } else { 0.7 }));
                v.text_size(rems(BADGE_FONT))
                    .line_height(rems(1.1))
                    .border_1()
                    .border_color(color)
                    .rounded(rems(0.25))
                    .px(rems(BADGE_PADDING))
                    .py(px(1.))
                    .text_color(foreground)
                    .whitespace_nowrap()
            })
            .child(text)
    }

    fn cell(&self, index: usize, (width, c): (f32, Colors)) -> Stateful<Div> {
        div()
            .id(("reader-td", index))
            .role(if self.header {
                Role::ColumnHeader
            } else {
                Role::Cell
            })
            .aria_column_index(index + 1)
            .aria_label(self.value.clone())
            .w(rems(width / BASE_REM))
            .min_w_0()
            .flex_shrink_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .items_start()
            .text_size(rems(TABLE_FONT))
            .line_height(rems(CELL_LINE))
            .px(rems(0.625))
            .py(rems(0.5625))
            .when(self.badge.is_some(), |v| v.px_1p5())
            .when(self.header, |v| {
                v.text_size(rems(HEADER_FONT))
                    .py_2()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.foreground.opacity(0.78))
            })
            .child(self.value_view(c))
    }

    fn highlights(&self, c: Colors) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
        let mut marks = self
            .emphasis
            .iter()
            .filter(|r| !r.is_empty())
            .map(|range| {
                (
                    range.clone(),
                    HighlightStyle {
                        font_weight: Some(FontWeight::BOLD),
                        ..Default::default()
                    },
                )
            })
            .collect::<Vec<_>>();
        if let Some(range) = self.muted.clone().filter(|r| !r.is_empty()) {
            marks.push((
                range,
                HighlightStyle {
                    color: Some(c.muted_fg),
                    ..Default::default()
                },
            ));
            marks.sort_by_key(|(r, _)| r.start);
        }
        marks
    }
}
