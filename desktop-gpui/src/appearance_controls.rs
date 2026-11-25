use super::*;
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{ActiveTheme, Icon},
};
pub(super) fn section(
    label: &'static str,
    hint: &'static str,
    icon: IconName,
    body: Div,
    c: Colors,
) -> Div {
    v_flex()
        .min_w_0()
        .w_full()
        .rounded(px(14.))
        .border_1()
        .border_color(c.border)
        .bg(c.panel)
        .overflow_hidden()
        .child(
            v_flex()
                .px_4()
                .py_3()
                .border_b_1()
                .border_color(c.border)
                .child(
                    h_flex()
                        .gap_2()
                        .child(Icon::from(icon).size_4().text_color(c.muted_fg))
                        .child(title(label).font_weight(FontWeight::SEMIBOLD)),
                )
                .child(description(hint, c).mt_1()),
        )
        .child(body)
}
pub(super) fn title(label: &'static str) -> Div {
    div().text_sm().font_weight(FontWeight::MEDIUM).child(label)
}
pub(super) fn description(hint: &'static str, c: Colors) -> Div {
    div()
        .text_xs()
        .line_height(rems(1.25))
        .text_color(c.muted_fg)
        .child(hint)
}
pub(super) fn caption(label: String, c: Colors) -> Div {
    div()
        .text_size(rems(0.6875))
        .text_color(c.muted_fg)
        .child(label)
}
pub(super) fn name(key: &str) -> String {
    let mut chars = key.chars();
    format!(
        "{}{}",
        chars.next().unwrap().to_ascii_uppercase(),
        chars.as_str()
    )
}
pub(super) fn zoom_label(zoom: u16) -> String {
    if zoom == 100 {
        "100%（默认）".into()
    } else {
        format!("{zoom}%")
    }
}
pub(super) fn segments(c: Colors) -> Div {
    h_flex()
        .w_full()
        .gap_1()
        .p_1()
        .rounded(px(10.))
        .border_1()
        .border_color(c.border)
        .bg(c.muted.opacity(0.4))
}
pub(super) fn segment(label: &'static str, active: bool, c: Colors, cx: &App) -> Button {
    let fg = cx.theme().primary_foreground;
    Button::new(label)
        .accessibility_label(label)
        .selected(active)
        .min_w_0()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .h_8()
        .rounded(px(6.))
        .text_xs()
        .text_color(c.muted_fg)
        .when(active, |s| s.bg(c.primary).text_color(fg).shadow_sm())
        .focus_visible(move |s| s.border_1().border_color(c.primary))
}
