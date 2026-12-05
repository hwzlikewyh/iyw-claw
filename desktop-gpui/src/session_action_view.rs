use super::*;
const SEARCH_PAGE: usize = 20;
impl SessionAction {
    fn button(&self, key: &'static str, label: &str, cx: &Context<Self>) -> gpui_kit::base::Button {
        let c = Colors::get(cx);
        gpui_kit::base::Button::new(key)
            .accessibility_label(label.to_owned())
            .flex()
            .items_center()
            .justify_center()
            .h(px(34.))
            .px_3()
            .rounded(px(10.))
            .text_sm()
            .hover(move |s| s.bg(c.muted))
            .disabled(self.busy)
            .child(text(label.to_owned()))
    }
    fn action_footer(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let label = match self.op {
            "rename" => "保存",
            "delete" => "确认删除",
            "copy-content" => "复制内容",
            "markdown" | "html" => "保存文件",
            _ => "",
        };
        let mut footer = h_flex().gap_2().justify_end().child(
            self.button("close-session-action", "关闭", cx)
                .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))),
        );
        if self.error.is_some() {
            footer = footer.child(
                self.button("reload-session-action", "重试读取", cx)
                    .on_click(cx.listener(|s, _, w, cx| s.load(w, cx))),
            );
        }
        if !label.is_empty() {
            footer = footer.child(
                self.button("submit-session-action", label, cx)
                    .bg(c.primary)
                    .text_color(white())
                    .disabled(self.busy || self.loading.is_some() || self.detail.is_none())
                    .on_click(cx.listener(|s, _, w, cx| s.submit(w, cx))),
            );
        }
        footer
    }
    fn search_rows(&self, matches: &[(usize, &Value, String)], cx: &Context<Self>) -> Div {
        let mut rows = v_flex().gap_3();
        for (index, turn, body) in matches
            .iter()
            .skip(self.page * SEARCH_PAGE)
            .take(SEARCH_PAGE)
        {
            let role = if turn["role"] == "user" {
                "用户"
            } else {
                "助手"
            };
            rows = rows.child(
                v_flex()
                    .p_3()
                    .gap_2()
                    .border_1()
                    .border_color(Colors::get(cx).border)
                    .rounded(px(8.))
                    .child(text(format!("第 {} 条 · {role}", index + 1)))
                    .child(text(body.clone())),
            );
        }
        rows
    }
    fn search(&self, detail: &Value, cx: &Context<Self>) -> Div {
        let query = self.input.read(cx).value().trim().to_lowercase();
        let matches: Vec<_> = detail["turns"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter_map(|(index, turn)| {
                let body = data::turn_text(turn);
                (!query.is_empty() && body.to_lowercase().contains(&query))
                    .then_some((index, turn, body))
            })
            .collect();
        let rows = self.search_rows(&matches, cx);
        v_flex()
            .gap_3()
            .child(Input::new(&self.input).aria_label("搜索消息"))
            .child(text(if query.is_empty() {
                "输入关键词查找会话消息".into()
            } else {
                format!("找到 {} 条消息", matches.len())
            }))
            .child(rows)
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        self.button("previous-search", "上一页", cx)
                            .disabled(self.page == 0)
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.page = s.page.saturating_sub(1);
                                cx.notify();
                            })),
                    )
                    .child(
                        self.button("next-search", "下一页", cx)
                            .disabled((self.page + 1) * SEARCH_PAGE >= matches.len())
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.page += 1;
                                cx.notify();
                            })),
                    ),
            )
    }
    fn details(&self, detail: &Value, cx: &Context<Self>) -> Div {
        let summary = &detail["summary"];
        let stats = &detail["session_stats"];
        let c = Colors::get(cx);
        let mut list = v_flex().gap_3();
        for (label, value) in [
            ("会话编号", summary["id"].to_string()),
            ("标题", value(&summary["title"])),
            (
                "智能体",
                crate::session_manager::builtin_name(summary["agent_type"].as_str().unwrap_or(""))
                    .unwrap_or("智能体")
                    .into(),
            ),
            ("模型", value(&summary["model"])),
            ("状态", status(summary["status"].as_str().unwrap_or(""))),
            ("创建时间", value(&summary["created_at"])),
            ("更新时间", value(&summary["updated_at"])),
            ("会话标识", value(&summary["external_id"])),
            ("总 Token", value(&stats["total_tokens"])),
            ("输入 Token", value(&stats["total_usage"]["input_tokens"])),
            ("输出 Token", value(&stats["total_usage"]["output_tokens"])),
            (
                "缓存读取",
                value(&stats["total_usage"]["cache_read_input_tokens"]),
            ),
            (
                "缓存写入",
                value(&stats["total_usage"]["cache_creation_input_tokens"]),
            ),
            (
                "确认消耗点数",
                value(&stats["confirmed_consumption"]["amount"]),
            ),
        ] {
            list = list.child(
                v_flex()
                    .gap_1()
                    .child(div().text_xs().text_color(c.muted_fg).child(text(label)))
                    .child(text(value)),
            );
        }
        list
    }
}
fn value(v: &Value) -> String {
    match v {
        Value::Null => "—".into(),
        Value::String(s) => s.clone(),
        _ => v.to_string(),
    }
}
fn status(s: &str) -> String {
    match s {
        "in_progress" => "进行中",
        "pending_review" => "待复查",
        "completed" => "已完成",
        "cancelled" => "已取消",
        _ => "—",
    }
    .into()
}
impl Render for SessionAction {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let mut body = v_flex().gap_4().text_sm();
        if let Some(detail) = &self.detail {
            body = body.child(match self.op {
                "search" => self.search(detail, cx),
                "details" => self.details(detail, cx),
                "rename" => v_flex().child(
                    Input::new(&self.input)
                        .aria_label("会话标题")
                        .disabled(self.busy),
                ),
                "delete" => v_flex().child(text(format!(
                    "删除「{}」？此操作不可撤销。",
                    value(&detail["summary"]["title"])
                ))),
                _ => v_flex().child(text(format!(
                    "{} · {} 条消息",
                    value(&detail["summary"]["title"]),
                    detail["turns"].as_array().map_or(0, Vec::len)
                ))),
            });
        }
        if self.loading.is_some() {
            body = body.child(text("正在读取会话…"));
        }
        body = body.when_some(self.error.clone(), |b, e| {
            b.child(div().text_color(c.danger()).child(text(e)))
        });
        let footer = self.action_footer(cx);
        v_flex()
            .p_5()
            .gap_4()
            .text_color(c.foreground)
            .font(crate::dialog_controls::font())
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text(title(self.op))),
            )
            .child(
                div()
                    .id("session-action-scroll")
                    .max_h(w.viewport_size().height - px(200.))
                    .overflow_y_scroll()
                    .child(body),
            )
            .child(footer)
    }
}
