use super::*;

impl Render for Usage {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = f32::from(w.viewport_size().width);
        self.content_width = viewport - if viewport >= 768. { 248. } else { 40. };
        let c = Colors::get(cx);
        let mut body = v_flex().gap_5();
        if let Some(error) = &self.error {
            body = body.child(form::status(error, true, cx));
        }
        if self.loading {
            body = body.child(form::status("加载用量…", false, cx));
        }
        if !self.stats.is_null() {
            if self.days != 1 {
                if let Some(today) = self.rows.last() {
                    body = body.child(
                        v_flex()
                            .gap_1()
                            .border_b_1()
                            .border_color(c.border)
                            .pb_2()
                            .child(
                                div()
                                    .text_sm()
                                    .line_height(rems(1.25))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(label(&["today", "title"])),
                            )
                            .child(self.summary(today, true, cx)),
                    );
                }
            }
            body = body.child(
                v_flex()
                    .gap_3()
                    .when(self.days != 1, |v| {
                        v.child(
                            div()
                                .text_sm()
                                .line_height(rems(1.25))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(
                                    label(&["period", "days"])
                                        .replace("{days}", &self.days.to_string()),
                                ),
                        )
                    })
                    .child(self.summary(&self.stats, false, cx)),
            );
            if number(&self.stats["totalTokens"])
                + number(&self.stats["sessionCount"])
                + number(&self.stats["totalPoints"])
                > 0.
            {
                body = body
                    .child(self.chart(cx))
                    .child(self.daily(cx))
                    .child(self.models(cx));
            } else {
                body = body.child(
                    v_flex()
                        .min_h(rems(13.))
                        .p_6()
                        .gap_3()
                        .items_center()
                        .justify_center()
                        .child(
                            gpui_kit::component::Icon::from(IconName::ChartColumn)
                                .size_8()
                                .text_color(c.muted_fg),
                        )
                        .child(
                            div()
                                .text_sm()
                                .line_height(rems(1.25))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(label(&["empty", "title"])),
                        )
                        .child(
                            form::status(&label(&["empty", "description"]), false, cx)
                                .text_xs()
                                .line_height(rems(1.)),
                        ),
                );
            }
        }
        body = body.child(self.sessions_view(cx));
        form::page_with_action(
            "native-settings-usage",
            (&label(&["title"]), "", IconName::ChartColumn),
            Some(self.controls(cx).into_any_element()),
            body,
            cx,
        )
    }
}
impl Usage {
    fn controls(&self, cx: &Context<Self>) -> Div {
        let owner = cx.weak_entity();
        h_flex()
            .gap_2()
            .child(
                Button::new("usage-period")
                    .h_8()
                    .px_3()
                    .min_w(rems(9.))
                    .text_sm()
                    .line_height(rems(1.25))
                    .rounded(px(8.))
                    .icon(IconName::CalendarDays)
                    .outline()
                    .label(if self.days == 1 {
                        "今天".into()
                    } else {
                        format!("最近 {} 天", self.days)
                    })
                    .dropdown_menu(move |mut menu, _, _| {
                        for days in PERIODS {
                            let owner = owner.clone();
                            menu = menu.item(
                                PopupMenuItem::new(if days == 1 {
                                    "今天".into()
                                } else {
                                    format!("最近 {days} 天")
                                })
                                .on_click(move |_, _, cx| {
                                    let _ = owner.update(cx, |s, cx| {
                                        s.days = days;
                                        s.load(cx)
                                    });
                                }),
                            );
                        }
                        menu
                    }),
            )
            .child(
                Button::new("usage-refresh")
                    .size_8()
                    .outline()
                    .rounded(px(8.))
                    .icon(IconName::RefreshCw)
                    .accessibility_label("刷新")
                    .disabled(self.loading)
                    .on_click(cx.listener(|s, _, _, cx| s.load(cx))),
            )
    }
}
