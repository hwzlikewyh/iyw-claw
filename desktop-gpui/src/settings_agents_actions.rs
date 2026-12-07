use super::*;

impl Agents {
    pub(super) fn operate(
        &mut self,
        command: &'static str,
        input: Value,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy || self.loading {
            return;
        }
        self.busy = true;
        self.error = None;
        self.message = "正在处理…".into();
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>(command, input) })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.busy = false;
                match result {
                    Ok(value) => {
                        if command == "set_agent_concurrency_settings" {
                            s.concurrency.update(cx, |input, cx| {
                                input.set_value(
                                    value["max_concurrent_subagents"]
                                        .as_u64()
                                        .unwrap_or(40)
                                        .to_string(),
                                    w,
                                    cx,
                                )
                            });
                            s.concurrency_settings = value.clone();
                        }
                        s.message = if value["activationState"] == "pending" {
                            "已准备，当前会话结束后自动生效".into()
                        } else if value.as_u64().is_some_and(|n| n > 0) {
                            "已保存；已运行的会话需要重新连接后生效".into()
                        } else {
                            "已完成".into()
                        };
                        let _ = s.owner.update(cx, |owner, cx| owner.reload(cx));
                        s.load(w, cx);
                    }
                    Err(error) => {
                        eprintln!("智能体设置操作失败，command={command}：{error}");
                        s.error = Some(error);
                        s.message.clear();
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn save_limit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Ok(limit) = self.concurrency.read(cx).value().trim().parse::<u32>() else {
            self.error = Some("并发数必须为 1–40 的整数".into());
            cx.notify();
            return;
        };
        if !(1..=40).contains(&limit) {
            self.error = Some("并发数必须为 1–40 的整数".into());
            cx.notify();
            return;
        }
        let mut settings = self.concurrency_settings.clone();
        settings["max_concurrent_subagents"] = limit.into();
        self.operate(
            "set_agent_concurrency_settings",
            json!({"settings":settings}),
            w,
            cx,
        );
    }
    pub(super) fn toggle(&mut self, enabled: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = self.agent() else { return };
        let input = json!({"agentType":key(agent),"enabled":enabled,"env":agent["env"],"modelProviderId":agent["model_provider_id"]});
        self.operate("acp_update_agent_env", input, w, cx);
    }
    pub(super) fn uninstall(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(agent) = self.agent() else { return };
        let agent_type = key(agent).to_owned();
        let confirm = w.prompt(
            PromptLevel::Warning,
            "卸载智能体",
            Some(&format!("确定卸载 {}？已有会话历史会保留。", name(agent))),
            &["取消", "卸载"],
            cx,
        );
        cx.spawn_in(w, async move |view, cx| {
            if confirm.await.ok() != Some(1) {
                return;
            }
            let _ = view.update_in(cx, |s, w, cx| {
                s.operate(
                    "acp_uninstall_agent",
                    json!({"agentType":agent_type,"taskId":uuid::Uuid::new_v4().to_string()}),
                    w,
                    cx,
                )
            });
        })
        .detach();
    }
    pub(super) fn detect(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.selected.is_empty() {
            return;
        }
        self.busy = true;
        let api = self.api.clone();
        let agent = self.selected.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Value>(
                        "acp_preflight",
                        json!({"agentType":agent,"forceRefresh":true}),
                    )
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(value) => {
                        s.checks = value;
                        s.error = None;
                    }
                    Err(error) => s.error = Some(error),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
