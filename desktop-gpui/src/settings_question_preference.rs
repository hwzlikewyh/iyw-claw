use super::*;

pub(super) struct QuestionSettings {
    api: Service,
    enabled: Option<bool>,
    busy: bool,
    error: Option<String>,
}

impl QuestionSettings {
    pub(super) fn new(api: Service) -> Self {
        let page = Self { api, enabled: None, busy: false, error: None };
        page
    }

    fn refresh(&mut self, desired: Option<bool>, cx: &mut Context<Self>) {
        if self.busy { return; }
        let api = self.api.clone();
        self.busy = true;
        self.error = None;
        cx.spawn(async move |view, cx| {
            let result = cx.background_executor().spawn(async move {
                match desired {
                    Some(enabled) => api.call::<Value>("set_question_settings",
                        json!({"settings":{"enabled":enabled}})),
                    None => api.call::<Value>("get_question_settings", json!({})),
                }
            }).await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(value) => {
                        s.enabled = value["enabled"].as_bool();
                        if s.enabled.is_none() { s.error = Some("提问设置返回无效".into()); }
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }
}

impl Render for QuestionSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let disabled = self.busy || self.enabled.is_none();
        let checked = self.enabled.unwrap_or(false);
        let status = if self.busy {
            "正在读取提问设置…".to_owned()
        } else if let Some(error) = &self.error {
            error.clone()
        } else if checked {
            "可调用直接提问工具并展示交互选项。".to_owned()
        } else {
            "关闭后，这类提问请求会返回空答案。".to_owned()
        };
        v_flex()
            .w_full().rounded(px(14.)).border_1().border_color(Colors::get(cx).border)
            .bg(Colors::get(cx).panel).p_4().gap_3()
            .child(div().font_weight(FontWeight::SEMIBOLD).text_sm().child("向用户提问"))
            .child(div().text_xs().line_height(px(20.)).text_color(Colors::get(cx).muted_fg).child(
                "允许智能体调用 ask_user_question 显示选项或简短问题卡。"
            ))
            .child(h_flex().justify_between().items_center().gap_3()
                .child(div().min_w_0().text_xs().line_height(px(18.)).child(status))
                .child(Switch::new("question-tool-enabled")
                    .accessibility_label("启用向用户提问")
                    .checked(checked)
                    .disabled(disabled)
                    .on_click(cx.listener(|s, value, _, cx| s.refresh(Some(*value), cx)))))
            .when_some(self.error.clone(), |view, error| {
                view.child(div().text_xs().text_color(Colors::get(cx).danger()).child(error))
                    .child(Button::new("retry-question-settings").outline().small().label("重试")
                        .on_click(cx.listener(|s, _, _, cx| s.refresh(None, cx))))
            })
    }
}
