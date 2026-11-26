use super::*;
use gpui_kit::base::Button;

const PREVIEW_UNITS: usize = 120;

pub(super) fn header(row: &Row, index: usize, window: &Window, cx: &App) -> Button {
    let text = row.data.detail.trim_end();
    let present = !text.trim().is_empty();
    let preview = tail(text).split_whitespace().collect::<Vec<_>>().join(" ");
    fold_button(("tool-step", index), "深度思考", cx)
        .w_full()
        .min_w_0()
        .py_0()
        .gap(px(5.))
        .text_sm()
        .line_height(px(20.))
        .min_h(px(if f32::from(window.viewport_size().width) <= 640. {
            44.
        } else {
            28.
        }))
        .disabled(!present)
        .child(div().flex_shrink_0().child("深度思考"))
        .when(present, |button| button.child(row.fold.arrow(12.)))
        .when(!row.fold.open && !preview.is_empty(), |button| {
            button.child(div().min_w_0().truncate().child(preview))
        })
}
fn tail(text: &str) -> &str {
    let mut units = 0;
    let mut start = text.len();
    for (index, ch) in text.char_indices().rev() {
        if units + ch.len_utf16() > PREVIEW_UNITS {
            break;
        }
        units += ch.len_utf16();
        start = index;
    }
    &text[start..]
}
