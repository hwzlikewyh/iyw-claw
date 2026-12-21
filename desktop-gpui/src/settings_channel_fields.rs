use crate::choice_menu::ChoiceMenu;
use super::*;
impl Setup {
    pub(super) fn field(&self, key: &'static str, caption: &str, cx: &Context<Self>) -> Div {
        v_flex()
            .gap_1p5()
            .child(
                div()
                    .text_xs()
                    .line_height(rems(1.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(caption.to_owned()),
            )
            .child(
                Input::new(&self.fields[key])
                    .bg(cx.theme().input.opacity(0.3))
                    .h_9()
                    .rounded(px(26.))
                    .text_sm()
                    .aria_label(caption.to_owned())
                    .disabled(self.busy || key == "base_url"),
            )
    }
    pub(super) fn credentials(&self, cx: &Context<Self>) -> Div {
        let mut body = v_flex().gap_4();
        match self.kind.as_str() {
            "lark" => {
                body = body
                    .child(self.field("app_id", "App ID", cx))
                    .child(self.field("token", "App Secret", cx))
                    .child(self.field("chat_id", "Chat ID", cx));
            }
            "wecom_ai_bot" => {
                body = body
                    .child(self.field("bot_id", &label(&["botId"]), cx))
                    .child(self.field("token", &label(&["botSecret"]), cx))
                    .child(self.field("chat_id", &label(&["defaultChatId"]), cx));
            }
            "dingtalk" => {
                body = body
                    .child(self.field("client_id", &label(&["clientId"]), cx))
                    .child(self.field("token", &label(&["clientSecret"]), cx));
            }
            "weixin" => {
                if !self.value("base_url", cx).is_empty() {
                    body = body.child(self.field("base_url", "Base URL", cx));
                }
            }
            "wecom" => {
                body=body.children(self.legacy.clone());
                body = body.child(
                    form::status(&label(&["wecomLegacyMigrationHint"]), false, cx).text_xs(),
                );
            }
            _ => {}
        }
        body
    }
    pub(super) fn agent_field(&self, cx: &Context<Self>) -> Div {
        let caption = self
            .agent
            .as_deref()
            .map(|key| {
                crate::session_manager::builtin_name(key)
                    .unwrap_or(key)
                    .to_owned()
            })
            .unwrap_or_else(|| label(&["defaultAgentNone"]));
        let mut choices = vec![(None, label(&["defaultAgentNone"]))];
        choices.extend(self.agents.iter().map(|agent| {
            let key = text_value(agent, "agent_type");
            let name = crate::session_manager::builtin_name(&key)
                .unwrap_or(agent["name"].as_str().unwrap_or("智能体"))
                .to_owned();
            (Some(key), name)
        }));
        let owner = cx.weak_entity();
        let selected_agent = self.agent.clone();
        let control = form::select("channel-default-agent", caption, cx)
            .w_full()
            .disabled(self.busy)
            .choices("默认智能体", move |menu| {
                for (key, name) in &choices {
                    let (owner, key) = (owner.clone(), key.clone());
                    menu.option(name.clone(), key == selected_agent, move |_, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            s.agent = key.clone();
                            cx.notify();
                        });
                    });
                }
            });
        v_flex()
            .gap_1p5()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .child(label(&["defaultAgent"])),
            )
            .child(control)
            .when(self.mode == Mode::Edit, |v| {
                v.child(form::status(&label(&["defaultAgentHint"]), false, cx).text_xs())
            })
    }
    pub(super) fn daily_fields(&self, cx: &Context<Self>) -> Div {
        v_flex()
            .gap_4()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .child(label(&["dailyReport"])),
                    )
                    .child(
                        Switch::new("channel-daily-report")
                            .checked(self.daily)
                            .disabled(self.busy)
                            .accessibility_label(label(&["dailyReport"]))
                            .on_click(cx.listener(|s, value: &bool, _, cx| {
                                s.daily = *value;
                                cx.notify();
                            })),
                    ),
            )
            .when(self.daily, |v| {
                v.child(self.field("time", &label(&["dailyReportTime"]), cx))
            })
    }
}
