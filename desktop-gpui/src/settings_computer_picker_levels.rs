use super::*;
use gpui_kit::component::tooltip::Tooltip;
impl Picker {
    pub(super) fn levels(
        &self,
        (id, level, disabled): (String, String, bool),
        change: impl Fn(&mut Self, &str, &mut Context<Self>) + 'static,
        cx: &Context<Self>,
    ) -> Div {
        let c = Colors::get(cx);
        let change = std::rc::Rc::new(change);
        div()
            .grid()
            .grid_cols(3)
            .gap_0p5()
            .rounded_full()
            .bg(c.muted)
            .p_0p5()
            .children(
                [
                    ("none", "levelNone"),
                    ("read", "levelRead"),
                    ("control", "levelControl"),
                ]
                .map(|(value, caption)| {
                    let active = level == value;
                    let change = change.clone();
                    let target = id.strip_prefix("app-").unwrap_or(&id);
                    let pending = self.pending_level(target, value);
                    let hint = match value {
                        "read" => Some("shareRead"),
                        "control" => Some("shareControl"),
                        _ if !active => Some("stopSharing"),
                        _ => None,
                    };
                    gpui_kit::base::Button::new(SharedString::from(format!("{id}-{value}")))
                        .accessibility_label(label(&["picker", caption]))
                        .selected(active)
                        .disabled(disabled)
                        .when(disabled, |b| b.opacity(0.6))
                        .when_some(hint, |b, key| {
                            b.tooltip(move |w, cx| Tooltip::new(label(&["picker", key])).build(w, cx))
                        })
                        .focus_visible(move |s| s.border_1().border_color(c.primary))
                        .h_6()
                        .gap_1()
                        .min_w_0()
                        .px_1p5()
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(rems(0.625))
                        .line_height(rems(0.875))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.muted_fg)
                        .when(active, |b| {
                            b.bg(c.background).text_color(c.foreground).shadow_sm()
                        })
                        .when(active && value != "none", |b| {
                            b.bg(if value == "read" {
                                rgb(if c.dark { 0x8b5cf6 } else { 0x7c3aed })
                            } else {
                                rgb(if c.dark { 0xef4444 } else { 0xdc2626 })
                            })
                            .text_color(white())
                        })
                        .when(!active, |b| {
                            b.hover(move |s| s.bg(c.background.opacity(0.6)).text_color(c.foreground))
                        })
                        .when(pending, |b| {
                            b.child(crate::running_badge::spinner(
                                px(12.),
                                c.muted_fg,
                                crate::running_badge::SESSION_PERIOD,
                            ))
                        })
                        .child(div().min_w_0().truncate().child(label(&["picker", caption])))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if !active {
                                change(s, value, cx);
                            }
                        }))
                }),
            )
    }
}
