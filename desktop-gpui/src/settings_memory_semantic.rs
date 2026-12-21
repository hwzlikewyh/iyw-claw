use super::*;
impl Panel {
    pub(super) fn search(&mut self, cx: &mut Context<Self>) {
        let query = self.query.read(cx).value().trim().to_owned();
        if self.busy || query.is_empty() {
            return;
        }
        if query.encode_utf16().count() > 512 {
            self.error = Some("搜索内容不能超过 512 字符".into());
            cx.notify();
            return;
        }
        self.busy = true;
        self.error = None;
        self.data = Value::Null;
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Value>("preview_user_memory_semantic", json!({"query":query}))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(value) => s.data = value,
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn semantic_view(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut body = section(cx).gap_2().border_t_1().child(
            h_flex()
                .gap_2()
                .child(
                    Input::new(&self.query)
                        .bg(cx.theme().input.opacity(0.3))
                        .h_9()
                        .rounded(px(26.))
                        .aria_label(label(&["semantic", "query"]))
                        .disabled(self.busy),
                )
                .child(
                    Button::new("search-memory-semantics")
                        .outline()
                        .size_9()
                        .rounded(px(26.))
                        .icon(IconName::Search)
                        .accessibility_label(label(&["semantic", "search"]))
                        .tooltip(label(&["semantic", "search"]))
                        .disabled(self.busy || self.query.read(cx).value().trim().is_empty())
                        .on_click(cx.listener(|s, _, _, cx| s.search(cx))),
                ),
        );
        if let Some(items) = self.data["items"].as_array() {
            if items.is_empty() {
                body =
                    body.child(form::status(&label(&["semantic", "empty"]), false, cx).text_xs());
            }
            for item in items {
                body = body.child(
                    div()
                        .py_2()
                        .border_b_1()
                        .border_color(c.border)
                        .text_sm()
                        .line_height(rems(1.5))
                        .child(value(item, "content")),
                );
            }
        }
        body
    }
}
