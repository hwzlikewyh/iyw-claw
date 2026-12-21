use super::*;

impl Turn {
    pub(super) fn system(&self, host: &PictureHost, window: &mut Window, cx: &mut App) -> Div {
        let colors = Colors::get(cx);
        let yellow = Hsla::from(rgb(0xeab308));
        let state = self.system_open.clone();
        let open = state.get();
        let header = Button::new("system-message")
            .accessibility_label("系统消息")
            .flex()
            .justify_start()
            .items_center()
            .gap_2()
            .px_3()
            .py(px(10.))
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(if colors.dark { 0xfacc15 } else { 0xa16207 }))
            .hover(move |s| s.bg(yellow.opacity(0.1)))
            .child(Icon::new(if open { IconName::ChevronDown } else { IconName::ChevronRight }).size(px(14.)))
            .child(Icon::new(IconName::Info).size(px(14.)))
            .child("系统消息")
            .when(!self.clock.is_empty(), |b| b.child(self.timestamp(colors).ml_auto()))
            .on_click(move |_, w, _| {
                state.set(!state.get());
                w.refresh();
            });
        v_flex()
            .min_w_0()
            .border_1()
            .rounded(px(8.))
            .border_color(yellow.opacity(0.3))
            .bg(yellow.opacity(0.05))
            .child(header)
            .when(open, |s| {
                s.child(
                    div()
                        .px_3()
                        .pb_3()
                        .pt(px(10.))
                        .border_t_1()
                        .border_color(yellow.opacity(0.2))
                        .text_sm()
                        .text_color(colors.muted_fg)
                        .child(self.body(host, window, cx)),
                )
            })
    }
}
