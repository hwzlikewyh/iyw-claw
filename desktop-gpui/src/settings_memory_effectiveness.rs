use super::*;
impl Panel {
    pub(super) fn effectiveness_view(&self, cx: &Context<Self>) -> Div {
        section(cx)
            .child(heading(
                &label(&["effectiveness", "title"]),
                Some(IconName::ChartColumn),
                self.refresh_button("effectiveness", cx),
                cx,
            ))
            .when(!self.data.is_null(), |v| {
                v.child(
                    h_flex()
                        .flex_wrap()
                        .gap_x_4()
                        .gap_y_1()
                        .text_xs()
                        .line_height(rems(1.))
                        .text_color(Colors::get(cx).muted_fg)
                        .children(
                            [
                                "deliveries",
                                "reviewed",
                                "used",
                                "irrelevant",
                                "outdated",
                                "unreviewed",
                            ]
                            .map(|key| {
                                div().child(format!(
                                    "{}: {}",
                                    label(&["effectiveness", key]),
                                    value(&self.data, key)
                                ))
                            }),
                        ),
                )
            })
            .child(
                form::status(&label(&["effectiveness", "boundary"]), false, cx)
                    .text_xs()
                    .line_height(rems(1.25)),
            )
    }
}
