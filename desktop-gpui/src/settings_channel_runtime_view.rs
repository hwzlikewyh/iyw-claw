use super::*;
impl Runtime {
    fn selectors(&self, cx: &Context<Self>) -> Div {
        let choices = self.channels.clone();
        let owner = cx.weak_entity();
        let caption = self
            .channels
            .iter()
            .find(|c| c["id"] == self.channel)
            .map(|c| text_value(c, "name"))
            .unwrap_or_default();
        let channel = form::select("runtime-channel", caption, cx)
            .max_w(rems(16.))
            .rounded(px(8.))
            .dropdown_menu(move |mut menu, _, _| {
                for item in &choices {
                    let (owner, id) = (owner.clone(), item["id"].as_i64().unwrap_or_default());
                    menu = menu.item(PopupMenuItem::new(text_value(item, "name")).on_click(
                        move |_, _, cx| {
                            let _ = owner.update(cx, |s, cx| {
                                if s.channel == id {
                                    return;
                                }
                                s.channel = id;
                                s.generation += 1;
                                s.items.clear();
                                s.cursor = Value::Null;
                                s.selected = None;
                                s.detail = None;
                                s.loading = false;
                                s.more = false;
                                s.load(false, cx);
                            });
                        },
                    ));
                }
                menu
            });
        let status = self.host.root.upgrade().and_then(|root| {
            root.read(cx)
                .statuses
                .iter()
                .find(|s| s["channel_id"] == self.channel)
                .map(|s| text_value(s, "status"))
        });
        h_flex()
            .flex_wrap()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .child(label(&["runtime", "channel"]))
                    .child(channel),
            )
            .child(
                form::status(
                    &format!(
                        "{}: {}",
                        label(&["runtime", "transport"]),
                        status
                            .map(|s| label(&["market", "status", &s]))
                            .unwrap_or_else(|| label(&["runtime", "phases", "unknown"]))
                    ),
                    false,
                    cx,
                )
                .text_xs(),
            )
    }
    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let counts = label(&["runtime", "counts"])
            .replace("{count}", &self.items.len().to_string())
            .replace(
                "{running}",
                &self
                    .items
                    .iter()
                    .filter(|item| active(item))
                    .count()
                    .to_string(),
            )
            .replace(
                "{waiting}",
                &self
                    .items
                    .iter()
                    .filter(|item| waiting(item))
                    .count()
                    .to_string(),
            );
        let owner = cx.weak_entity();
        let filter = form::select(
            "runtime-filter",
            label(&["runtime", "filters", self.filter]),
            cx,
        )
        .h_8()
        .rounded(px(8.))
        .text_xs()
        .dropdown_menu(move |mut menu, _, _| {
            for filter in ["all", "active", "waiting", "attention"] {
                let owner = owner.clone();
                menu = menu.item(
                    PopupMenuItem::new(label(&["runtime", "filters", filter])).on_click(
                        move |_, _, cx| {
                            let _ = owner.update(cx, |s, cx| {
                                s.filter = filter;
                                cx.notify();
                            });
                        },
                    ),
                );
            }
            menu
        });
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .justify_between()
                    .gap_3()
                    .child(form::status(&counts, false, cx).text_xs())
                    .child(
                        Button::new("runtime-refresh")
                            .outline()
                            .h_8()
                            .px_3()
                            .rounded(px(26.))
                            .text_sm()
                            .icon(IconName::RefreshCw)
                            .label(label(&["runtime", "refresh"]))
                            .disabled(self.loading)
                            .on_click(cx.listener(|s, _, _, cx| s.load(false, cx))),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(form::status(&label(&["runtime", "filter"]), false, cx).text_xs())
                    .child(filter),
            )
    }
    fn list(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let visible: Vec<_> = self
            .items
            .iter()
            .filter(|item| match self.filter {
                "active" => active(item),
                "waiting" => waiting(item),
                "attention" => matches!(
                    item["phase"].as_str(),
                    Some("failed" | "stopped" | "disconnected" | "unknown")
                ),
                _ => true,
            })
            .collect();
        let mut body = v_flex();
        for (index, item) in visible.iter().enumerate() {
            let item = (*item).clone();
            let selected = item["conversationId"].as_i64() == self.selected;
            body = body.child(
                gpui_kit::base::Button::new(("runtime-conversation", index))
                    .accessibility_label(text_value(&item, "title"))
                    .selected(selected)
                    .w_full()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(c.border)
                    .flex()
                    .justify_start()
                    .when(selected, |v| v.bg(c.muted))
                    .hover(move |v| v.bg(c.muted.opacity(0.5)))
                    .child(
                        v_flex()
                            .w_full()
                            .min_w_0()
                            .gap_1p5()
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .line_height(rems(1.25))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(
                                        item["title"]
                                            .as_str()
                                            .filter(|s| !s.is_empty())
                                            .map(str::to_owned)
                                            .unwrap_or_else(|| label(&["runtime", "untitled"])),
                                    ),
                            )
                            .child(
                                form::status(
                                    &format!(
                                        "{} · {}",
                                        label(&[
                                            "runtime",
                                            "phases",
                                            item["phase"].as_str().unwrap_or("unknown")
                                        ]),
                                        label(&["runtime", "messageCount"])
                                            .replace("{count}", &item["messageCount"].to_string())
                                    ),
                                    false,
                                    cx,
                                )
                                .text_xs(),
                            )
                            .child(
                                form::status(&text_value(&item, "updatedAt"), false, cx)
                                    .text_size(rems(0.6875)),
                            ),
                    )
                    .on_click(cx.listener(move |s, _, w, cx| s.choose(item.clone(), w, cx))),
            );
        }
        if visible.is_empty() {
            body = body.child(
                form::status(
                    &label(&[
                        "runtime",
                        if self.loading {
                            "loading"
                        } else {
                            "noConversations"
                        },
                    ]),
                    false,
                    cx,
                )
                .p_6(),
            );
        }
        if !self.cursor.is_null() {
            body = body.child(
                Button::new("runtime-more-conversations")
                    .ghost()
                    .h_9()
                    .w_full()
                    .rounded(px(26.))
                    .label(label(&["runtime", "loadMore"]))
                    .disabled(self.more)
                    .on_click(cx.listener(|s, _, _, cx| s.load(true, cx))),
            );
        }
        body
    }
}
impl Render for Runtime {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.channels.is_empty() {
            return form::status(&label(&["runtime", "noChannels"]), false, cx)
                .border_y_1()
                .border_color(Colors::get(cx).border)
                .py_12()
                .text_center();
        }
        let c = Colors::get(cx);
        let width = f32::from(w.viewport_size().width)
            - if w.viewport_size().width >= px(768.) {
                248.
            } else {
                40.
            };
        let wide = width >= 1024.;
        let browser = h_flex()
            .min_h(rems(32.))
            .overflow_hidden()
            .rounded(rems(0.625))
            .border_1()
            .border_color(c.border)
            .items_stretch()
            .when(wide || self.detail.is_none(), |v| {
                v.child(
                    div()
                        .id("runtime-conversation-list")
                        .max_h(w.viewport_size().height * 0.7)
                        .overflow_y_scroll()
                        .border_r_1()
                        .border_color(c.border)
                        .when(wide, |v| v.w(rems(18.)).flex_shrink_0())
                        .when(!wide, |v| v.w_full())
                        .child(self.list(cx)),
                )
            })
            .children(self.detail.clone())
            .when(wide && self.detail.is_none(), |v| {
                v.child(form::status(&label(&["runtime", "selectConversation"]), false, cx).p_8())
            });
        v_flex()
            .gap_3()
            .child(self.selectors(cx))
            .child(
                Input::new(&self.query)
                    .bg(cx.theme().input.opacity(0.3))
                    .h_9()
                    .rounded(px(26.))
                    .aria_label(label(&["runtime", "search"])),
            )
            .child(self.toolbar(cx))
            .children(self.error.as_ref().map(|e| form::status(e, true, cx)))
            .child(browser)
    }
}
