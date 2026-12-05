use super::*;
use gpui_kit::{
    base::{SelectableText, TextSelectionHandle},
    component::h_flex,
};

const MAX_ROWS: usize = 5000;
const MAX_COLUMNS: usize = 100;
const COLUMN_WIDTH: f32 = 160.;

pub(crate) struct Sheet {
    rows: Vec<Vec<String>>,
    columns: usize,
}

impl Sheet {
    pub(crate) fn read(text: &str, delimiter: char) -> (Self, bool) {
        let mut sheet = Self {
            rows: Vec::new(),
            columns: 0,
        };
        let mut row = Vec::new();
        let mut cell = String::new();
        let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
        let mut quoted = false;
        let mut clipped = false;
        while let Some(ch) = chars.next() {
            match ch {
                '"' if quoted && chars.next_if_eq(&'"').is_some() => cell.push('"'),
                '"' => quoted = !quoted,
                ch if ch == delimiter && !quoted => push_cell(&mut row, &mut cell, &mut clipped),
                '\r' | '\n' if !quoted => {
                    if ch == '\r' {
                        chars.next_if_eq(&'\n');
                    }
                    push_cell(&mut row, &mut cell, &mut clipped);
                    sheet.push(&mut row);
                    if sheet.rows.len() == MAX_ROWS {
                        return (sheet, clipped || chars.peek().is_some());
                    }
                }
                ch if row.len() < MAX_COLUMNS => cell.push(ch),
                _ => clipped = true,
            }
        }
        if !row.is_empty() || !cell.is_empty() {
            push_cell(&mut row, &mut cell, &mut clipped);
            sheet.push(&mut row);
        }
        (sheet, clipped)
    }

    fn push(&mut self, row: &mut Vec<String>) {
        self.columns = self.columns.max(row.len());
        self.rows.push(std::mem::take(row));
    }
}

fn push_cell(row: &mut Vec<String>, cell: &mut String, clipped: &mut bool) {
    if row.len() < MAX_COLUMNS {
        row.push(std::mem::take(cell));
    } else {
        cell.clear();
        *clipped = true;
    }
}

pub(crate) struct Table {
    sheet: Sheet,
    layout: ListState,
    selection: TextSelectionHandle,
}

impl Table {
    pub(crate) fn new(sheet: Sheet, cx: &mut App) -> Self {
        let copy_text = sheet
            .rows
            .iter()
            .map(|row| row.join("\t"))
            .collect::<Vec<_>>()
            .join("\n");
        let layout = ListState::new(
            sheet.rows.len().saturating_sub(1),
            ListAlignment::Top,
            px(128.),
        );
        Self {
            sheet,
            layout,
            selection: TextSelectionHandle::new(copy_text, cx),
        }
    }

    fn row(&self, index: usize, cx: &App) -> Div {
        let colors = Colors::get(cx);
        let mut row = h_flex().w_full().items_stretch().text_xs();
        if index == 0 {
            row = row.bg(colors.muted).font_weight(FontWeight::MEDIUM);
        } else if index % 2 == 1 {
            row = row.bg(colors.muted.opacity(0.2));
        }
        for column in 0..self.sheet.columns {
            let text = self
                .sheet
                .rows
                .get(index)
                .and_then(|row| row.get(column))
                .cloned()
                .unwrap_or_default();
            let label = if index == 0 && text.is_empty() {
                format!("列 {}", column + 1)
            } else {
                text
            };
            let order = index * MAX_COLUMNS + column;
            let cell =
                SelectableText::with_handle(("csv-cell", order), self.selection.clone(), label)
                    .document_order(order as u64);
            row = row.child(
                div()
                    .flex_1()
                    .min_w(px(COLUMN_WIDTH))
                    .px_3()
                    .py_2()
                    .border_color(colors.border)
                    .border_b_1()
                    .border_r_1()
                    .child(cell),
            );
        }
        row
    }
}

impl Render for Table {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.entity();
        let body = list(self.layout.clone(), move |index, _, cx| {
            owner.read(cx).row(index + 1, cx).into_any_element()
        })
        .flex_1()
        .min_h_0();
        div()
            .id("csv-scroll")
            .size_full()
            .overflow_x_scroll()
            .child(
                v_flex()
                    .h_full()
                    .w_full()
                    .min_w(px(self.sheet.columns as f32 * COLUMN_WIDTH))
                    .child(self.row(0, cx).flex_shrink_0())
                    .child(body),
            )
    }
}
