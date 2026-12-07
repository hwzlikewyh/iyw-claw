use super::*;
impl Picker {
    pub(super) fn unshareable(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let windows: Vec<_> = self
            .windows
            .iter()
            .filter(|v| !v["notGrantable"].is_null())
            .collect();
        if windows.is_empty() {
            return div();
        }
        v_flex()
            .items_start()
            .child(
                Button::new("show-unshareable-windows")
                    .ghost()
                    .h_7()
                    .px_0()
                    .text_xs()
                    .icon(if self.show_unshareable {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .label(
                        label(&["picker", "unshareable"])
                            .replace("{count}", &windows.len().to_string()),
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.show_unshareable = !s.show_unshareable;
                        cx.notify();
                    })),
            )
            .when(self.show_unshareable, |v| {
                v.child(
                    v_flex()
                        .mt_2()
                        .w_full()
                        .rounded(rems(0.875))
                        .border_1()
                        .border_color(c.border)
                        .children(windows.iter().map(|w| {
                            h_flex()
                                .gap_2p5()
                                .px_3()
                                .py_2()
                                .border_b_1()
                                .border_color(c.border)
                                .child(
                                    Icon::from(IconName::ShieldOff)
                                        .size(px(14.))
                                        .text_color(c.muted_fg),
                                )
                                .child(div().min_w_0().flex_1().truncate().text_xs().child(
                                    format!(
                                        "{} · {}",
                                        w["appName"].as_str().unwrap_or_default(),
                                        w["title"].as_str().unwrap_or_default()
                                    ),
                                ))
                                .child(
                                    form::status(
                                        &label(&[
                                            "picker",
                                            "notGrantable",
                                            w["notGrantable"].as_str().unwrap_or_default(),
                                        ]),
                                        false,
                                        cx,
                                    )
                                    .text_size(rems(0.625)),
                                )
                        })),
                )
            })
            .when(
                self.show_unshareable && windows.iter().any(|w| w["notGrantable"] == "own-app"),
                |v| {
                    v.child(
                        form::status(&label(&["picker", "ownAppWhy"]), false, cx)
                            .mt_2()
                            .text_size(rems(0.625)),
                    )
                },
            )
    }
}
