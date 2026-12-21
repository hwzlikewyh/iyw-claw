use crate::choice_menu::ChoiceMenu;
use super::*;
impl Computer {
    fn toggle_row(
        &self,
        (key, title, icon): (&'static str, &'static str, IconName),
        cx: &Context<Self>,
    ) -> Div {
        let c = Colors::get(cx);
        let toggle = Switch::new(key)
            .checked(self.draft[key] == true)
            .disabled(self.settings.is_null() || self.busy)
            .accessibility_label(label(&["settings", title, "label"]))
            .on_click(cx.listener(move |s, value: &bool, _, cx| {
                s.draft[key] = (*value).into();
                cx.notify();
            }));
        div()
            .p_3()
            .border_t_1()
            .border_color(c.border)
            .child(heading(
                (
                    label(&["settings", title, "label"]),
                    label(&["settings", title, "hint"]),
                    Some(icon),
                ),
                Some(toggle.into_any_element()),
                cx,
            ))
    }
    fn choice(
        &self,
        (key, caption): (&'static str, String),
        options: Vec<(Value, String)>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let owner = cx.weak_entity();
        let selected = options.iter().find(|(_, name)| name == &caption).map(|(value, _)| value.clone());
        Button::new(key)
            .outline()
            .h_8()
            .w(rems(10.))
            .px_3()
            .text_sm()
            .line_height(rems(1.25))
            .rounded(px(26.))
            .dropdown_caret(true)
            .label(caption.clone())
            .disabled(
                self.settings.is_null()
                    || self.busy
                    || (key == "defaultDelivery" && self.draft["allowForeground"] != true),
            )
            .choices(caption, move |menu| {
                for (value, label) in &options {
                    let owner = owner.clone();
                    let value = value.clone();
                    menu.option(label.clone(), Some(&value) == selected.as_ref(), move |_, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            s.draft[key] = value.clone();
                            cx.notify();
                        });
                    });
                }
            })
    }
    fn settings_view(&self, cx: &Context<Self>) -> Div {
        let ttl = self.draft["grantTtlMinutes"].as_u64().unwrap_or(30);
        let ttl_label = |minutes: u64| {
            if minutes == 0 {
                label(&["settings", "ttl", "never"])
            } else {
                label(&["settings", "ttl", "minutes"]).replace("{minutes}", &minutes.to_string())
            }
        };
        let ttl_control = self.choice(
            ("grantTtlMinutes", ttl_label(ttl)),
            [10, 30, 60, 240, 0]
                .map(|n| (json!(n), ttl_label(n)))
                .to_vec(),
            cx,
        );
        let first = card(
            v_flex()
                .child(div().p_3().child(heading(
                    (
                        label(&["settings", "ttl", "label"]),
                        label(&["settings", "ttl", "hint"]),
                        None,
                    ),
                    Some(ttl_control.into_any_element()),
                    cx,
                )))
                .child(self.blocklist(cx)),
            cx,
        );
        let mut body = v_flex()
            .gap_3()
            .child(heading(
                (
                    label(&["settings", "title"]),
                    label(&["settings", "description"]),
                    Some(IconName::AppWindow),
                ),
                None,
                cx,
            ))
            .children(
                self.error
                    .as_ref()
                    .map(|e| form::status(e, true, cx).text_xs().line_height(rems(1.25))),
            )
            .child(first);
        if self.available["available"] == true {
            let foreground = self.draft["allowForeground"] == true;
            let delivery = if foreground && self.draft["defaultDelivery"] == "foreground" {
                "foreground"
            } else {
                "background"
            };
            let choice = self.choice(
                (
                    "defaultDelivery",
                    label(&["settings", "delivery", delivery]),
                ),
                ["background", "foreground"]
                    .map(|v| (json!(v), label(&["settings", "delivery", v])))
                    .to_vec(),
                cx,
            );
            body = body.child(card(
                v_flex()
                    .child(
                        self.toggle_row(("allowForeground", "foreground", IconName::Layers), cx)
                            .border_t_0(),
                    )
                    .child(
                        div()
                            .p_3()
                            .border_t_1()
                            .border_color(Colors::get(cx).border)
                            .child(heading(
                                (
                                    label(&["settings", "delivery", "label"]),
                                    label(&[
                                        "settings",
                                        "delivery",
                                        if foreground { "hint" } else { "hintOff" },
                                    ]),
                                    Some(IconName::MousePointerClick),
                                ),
                                Some(choice.into_any_element()),
                                cx,
                            )),
                    ),
                cx,
            ));
            body = body.child(card(
                v_flex()
                    .child(
                        self.toggle_row(("launchEnabled", "launch", IconName::AppWindow), cx)
                            .border_t_0(),
                    )
                    .child(self.toggle_row(
                        ("clipboardEnabled", "clipboard", IconName::ClipboardList),
                        cx,
                    ))
                    .when(self.available["platform"] != "linux", |v| {
                        v.child(
                            self.toggle_row(("screenEnabled", "screen", IconName::ScreenShare), cx),
                        )
                    }),
                cx,
            ));
        }
        body = body.child(card(
            h_flex()
                .items_start()
                .gap_2()
                .p_3()
                .child(Icon::from(IconName::Monitor).size_4())
                .child(
                    form::status(&label(&["settings", "boundary"]), false, cx)
                        .text_xs()
                        .line_height(rems(1.25)),
                ),
            cx,
        ));
        body.child(
            h_flex().justify_end().child(
                Button::new("save-computer-settings")
                    .primary()
                    .h_8()
                    .px_3()
                    .text_sm()
                    .rounded(px(26.))
                    .label(label(&[
                        "settings",
                        if self.busy { "saving" } else { "save" },
                    ]))
                    .disabled(self.settings.is_null() || self.busy || !self.dirty())
                    .on_click(cx.listener(|s, _, _, cx| s.save(None, cx))),
            ),
        )
    }
}
impl Render for Computer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let enabled = self.settings["enabled"] == true;
        let available = self.available["available"] == true;
        let toggle = Switch::new("computer-enabled")
            .checked(enabled)
            .accessibility_label(label(&["settings", "switch", "label"]))
            .disabled(self.settings.is_null() || self.busy || (!available && !enabled))
            .on_click(cx.listener(|s, value, _, cx| s.save(Some(*value), cx)));
        div()
            .id("native-computer-settings")
            .size_full()
            .overflow_y_scroll()
            .child(
                v_flex()
                    .p_4()
                    .gap_4()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .line_height(rems(1.25))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(label(&["settings", "pageTitle"])),
                            )
                            .child(
                                form::status(&label(&["settings", "pageDescription"]), false, cx)
                                    .text_xs()
                                    .line_height(rems(1.)),
                            ),
                    )
                    .child(section(
                        heading(
                            (
                                label(&["settings", "switch", "label"]),
                                label(&["settings", "switch", "hint"]),
                                Some(IconName::Monitor),
                            ),
                            Some(toggle.into_any_element()),
                            cx,
                        ),
                        cx,
                    ))
                    .when(!available, |v| {
                        v.child(
                            form::status(&label(&["settings", "unavailable"]), false, cx).text_xs(),
                        )
                    })
                    .when(available && enabled, |v| v.child(self.sharing_view(cx)))
                    .child(section(self.settings_view(cx), cx))
                    .when(self.error.is_some(), |v| {
                        v.child(
                            Button::new("reload-computer-settings")
                                .outline()
                                .h_8()
                                .px_3()
                                .text_sm()
                                .rounded(px(26.))
                                .label("重试")
                                .disabled(self.busy || self.loading)
                                .on_click(cx.listener(|s, _, _, cx| s.load(cx))),
                        )
                    })
                    .when(!self.message.is_empty(), |v| {
                        v.child(form::status(&self.message, false, cx).text_xs())
                    }),
            )
    }
}
