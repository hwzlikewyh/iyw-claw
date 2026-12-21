use super::*;
impl Channels {
    fn header(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let connected = self.channels.iter().filter(|row| !draft(row)).count();
        let drafts = self.channels.len() - connected;
        let narrow = f32::from(w.viewport_size().width) < 848.;
        let mut buttons = div().id("channel-view-tabs").role(Role::TabList).aria_label("渠道视图")
            .grid()
            .grid_cols(3)
            .rounded_md()
            .border_1()
            .border_color(c.border)
            .bg(c.muted.opacity(0.4))
            .p_1();
        for view in ["connected", "runtime", "market"] {
            let active = self.selected == view;
            let title = label(&["market", "views", view]).replace(
                "{count}",
                &if view == "connected" {
                    connected
                } else {
                    drafts
                }
                .to_string(),
            );
            buttons = buttons.child(
                gpui_kit::base::Button::new(view)
                    .role(Role::Tab)
                    .accessibility_label(title.clone())
                    .selected(active)
                    .hover(move |v| v.text_color(c.foreground).bg(c.background.opacity(0.65)))
                    .focus_visible(move |v| v.text_color(c.primary_text()).bg(c.background))
                    .active(move |v| v.bg(c.primary.opacity(0.1)))
                    .min_w_0()
                    .px_3()
                    .py_1p5()
                    .rounded_sm()
                    .text_xs()
                    .line_height(rems(1.))
                    .when(!narrow, |b| b.min_w(rems(7.)))
                    .text_color(if active { c.foreground } else { c.muted_fg })
                    .when(active, |b| {
                        b.bg(c.background)
                            .font_weight(FontWeight::MEDIUM)
                            .shadow_sm()
                    })
                    .child(div().min_w_0().truncate().child(title))
                    .on_click(cx.listener(move |s, _, w, cx| s.select(view, None, w, cx))),
            );
        }
        let navigation = div()
            .flex()
            .gap_2()
            .when(narrow, |v| v.flex_col())
            .when(!narrow, |v| v.items_center().justify_between())
            .child(buttons)
            .when(self.selected == "connected", |v| {
                v.child(
                    Button::new("add-chat-channel")
                        .primary()
                        .h_8()
                        .px_3()
                        .rounded(px(26.))
                        .text_sm()
                        .icon(IconName::Plus)
                        .label(label(&["addChannel"]))
                        .on_click(cx.listener(|s, _, w, cx| s.select("market", None, w, cx))),
                )
            });
        navigation
    }
}
impl Render for Channels {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex().gap_4();
        let alpha = self.motion.sample(self.selected, !cx.reduce_motion(), w);
        if self.loading {
            body = body.child(
                h_flex()
                    .min_h(rems(10.))
                    .justify_center()
                    .child(form::status(&label(&["loading"]), false, cx)),
            );
        } else {
            body = body.child(self.header(w, cx));
            let panel = match self.selected {
                "market" => div().child(self.market(w, cx)),
                "runtime" => div().children(self.runtime.clone()),
                _ => div().child(self.connected(w, cx)),
            };
            body = body.child(crate::page_motion::present(panel.min_w_0().w_full(), alpha));
        }
        body = body.children(self.error.as_ref().map(|e| form::status(e, true, cx)));
        form::page(
            "native-chat-channels",
            (
                &label(&["sectionTitle"]),
                &label(&["sectionDescription"]),
                IconName::SendHorizontal,
            ),
            body,
            cx,
        )
    }
}
