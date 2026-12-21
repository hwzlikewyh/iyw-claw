use super::*;

pub(super) fn header(c: Colors) -> Div {
    v_flex()
        .min_w_0()
        .flex_shrink_0()
        .px_6()
        .pt_6()
        .gap_1p5()
        .child(
            div()
                .id("window-picker-title")
                .role(Role::Heading)
                .aria_label(Picker::title())
                .pr_10()
                .text_lg()
                .line_height(rems(1.75))
                .font_weight(FontWeight::MEDIUM)
                .child(Picker::title()),
        )
        .child(
            div()
                .text_sm()
                .line_height(rems(1.25))
                .text_color(c.muted_fg)
                .child(label(&["picker", "description"])),
        )
}

pub(super) fn skeletons(columns: usize, c: Colors, scope: (&Window, &App)) -> AnyElement {
    let tile = || {
        v_flex()
            .min_w_0()
            .rounded(rems(1.125))
            .overflow_hidden()
            .border_1()
            .border_color(c.border)
            .child(div().w_full().aspect_ratio(16. / 9.).bg(c.muted))
            .child(
                v_flex()
                    .gap_1p5()
                    .p_2p5()
                    .border_t_1()
                    .border_color(c.border)
                    .child(div().h_3().w(relative(2. / 3.)).rounded_md().bg(c.muted))
                    .child(div().h_2p5().w(relative(0.5)).rounded_md().bg(c.muted)),
            )
    };
    let grid = div()
        .grid()
        .grid_cols(columns as u16)
        .gap_3()
        .children((0..4).map(|_| tile()));
    let (w, cx) = scope;
    if !crate::control_motion::decorative_motion(w, cx) {
        return grid.into_any_element();
    }
    let pulse = Animation::new(Duration::from_secs(2))
        .repeat_synced()
        .with_max_fps(crate::control_motion::text_rate(w, cx));
    grid.with_animation("window-loading", pulse, |v, phase| {
        v.opacity(0.75 + (phase * std::f32::consts::TAU).cos() * 0.25)
    })
    .into_any_element()
}

pub(super) fn empty(no_windows: bool, c: Colors) -> Div {
    let key = if no_windows { "empty" } else { "noneShareable" };
    v_flex()
        .gap_2()
        .px_6()
        .py_10()
        .items_center()
        .justify_center()
        .text_center()
        .text_sm()
        .text_color(c.muted_fg)
        .border_1()
        .border_color(c.border)
        .rounded(rems(1.125))
        .child(
            Icon::from(IconName::AppWindow)
                .size_6()
                .text_color(c.muted_fg.opacity(0.5)),
        )
        .child(label(&["picker", key]))
}

impl Picker {
    pub(super) fn alerts(&self, cx: &Context<Self>) -> Option<Div> {
        let c = Colors::get(cx);
        let permissions = &self.status["permissions"];
        let blocked = permissions["required"] == true && permissions["screenRecording"] == false;
        if !blocked && self.error.is_none() && self.notice.is_empty() {
            return None;
        }
        let warning = Hsla::from(rgb(if c.dark { 0xfbbf24 } else { 0xb45309 }));
        let style = |color: Hsla| {
            h_flex()
                .gap_2p5()
                .border_1()
                .border_color(color.opacity(0.3))
                .rounded(rems(0.875))
                .px_3()
                .py_2()
                .text_xs()
                .line_height(rems(1.))
                .bg(color.opacity(0.05))
                .text_color(color)
        };
        Some(
            v_flex()
                .gap_2()
                .px_6()
                .pb_3()
                .flex_shrink_0()
                .when(blocked, |v| {
                    v.child(
                        style(warning)
                            .child(Icon::from(IconName::TriangleAlert).size_4())
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(label(&["picker", "noScreenRecording"])),
                            )
                            .child(
                                Button::new("share-recording-permission")
                                    .outline()
                                    .rounded_full()
                                    .label(label(&["permissions", "request"]))
                                    .disabled(self.changing() || self.loading)
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.run(
                                            (
                                                "computer_request_permission",
                                                json!({"permission":"screenRecording"}),
                                            ),
                                            cx,
                                        );
                                    })),
                            ),
                    )
                })
                .children(self.error.as_ref().map(|message| {
                    style(c.danger())
                        .child(Icon::from(IconName::TriangleAlert).size_4())
                        .child(div().min_w_0().flex_1().line_clamp(3).child(message.clone()))
                }))
                .when(!self.notice.is_empty(), |v| {
                    v.child(style(c.muted_fg).child(self.notice.clone()))
                }),
        )
    }
}
