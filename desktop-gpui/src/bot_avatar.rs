use super::*;
use crate::appearance::Colors;

pub(super) const FACES: [&str; 12] = ["🦊", "🐼", "🐳", "🐱", "🐶", "🐸", "🦉", "🐙", "🐯", "🐧", "🐨", "🦁"];
pub(crate) fn face(index: Option<usize>) -> &'static str {
    FACES.get(index.unwrap_or_default()).copied().unwrap_or(FACES[0])
}
pub(crate) fn badge(index: Option<usize>, large: bool, cx: &App) -> Div {
    h_flex()
        .flex_shrink_0()
        .justify_center()
        .rounded_full()
        .bg(Colors::get(cx).muted)
        .size(rems(if large { 1.75 } else { 1.25 }))
        .text_size(rems(if large { 1.125 } else { 0.875 }))
        .line_height(relative(1.))
        .child(face(index))
}
pub(super) fn member_label(
    (avatar, label, agent): (Option<usize>, String, String),
    cx: &App,
) -> Div {
    h_flex()
        .flex_1()
        .min_w_0()
        .gap(rems(0.625))
        .child(badge(avatar, false, cx))
        .child(div().flex_1().min_w_0().truncate().child(label))
        .child(div().flex_shrink_0().text_xs().text_color(crate::composer_dropdown::secondary(cx)).child(agent))
}
