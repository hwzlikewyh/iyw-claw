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
        if self.busy || self.loading || self.selected.is_empty() {
            return;
        }
        self.check_selected(Ok("检测完成".into()), cx);
    }

    pub(super) fn check_selected(&mut self, result: Result<String, String>, cx: &mut Context<Self>) {
        self.busy = true;
        self.error = None;
        self.message = "正在检测…".into();
        let api = self.api.clone();
        let agent = self.selected.clone();
        cx.spawn(async move |view, cx| {
            let (status, checks) = cx
                .background_executor()
                .spawn(async move {
                    let status = agent_status(&api, &agent);
                    let checks = api.call::<Value>(
                        "acp_preflight",
                        json!({"agentType":agent,"forceRefresh":true}),
                    );
                    (status, checks)
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                s.message.clear();
                s.checks = checks.unwrap_or_else(|_| {
                    eprintln!("智能体基础环境检测失败");
                    Value::Null
                });
                if let Ok(status) = status {
                    s.sync_status(&status, cx);
                    s.show_check_result(result);
                } else {
                    eprintln!("智能体安装状态回读失败");
                    s.error = Some("暂时无法确认本地安装状态，请重新检测。".into());
                }
                s.load_versions(false, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn sync_status(&mut self, status: &Value, cx: &mut Context<Self>) {
        let Some(agent) = self.agents.iter_mut().find(|a| key(a) == self.selected) else {
            return;
        };
        let mut changed = false;
        for field in ["available", "enabled", "installed_version"] {
            if agent[field] != status[field] {
                agent[field] = status[field].clone();
                changed = true;
            }
        }
        if changed {
            let _ = self.owner.update(cx, |owner, cx| owner.reload(cx));
        }
    }

    fn show_check_result(&mut self, result: Result<String, String>) {
        let Some(agent) = self.agent() else { return };
        let installed = agent["installed_version"].as_str().is_some_and(|v| !v.is_empty());
        let ready = agent["available"] == true && self.checks["passed"] == true;
        let current = installed && agent["installed_version"] == agent["registry_version"];
        match result {
            Err(error) if error.contains("AGENT_NO_UPDATE_AVAILABLE") => {
                eprintln!("智能体没有可用更新，推荐版本相符={current}，基础环境正常={ready}");
                if current && ready {
                    self.message = "没有可用更新，已刷新本地版本。".into();
                } else {
                    self.error = Some("没有可用更新，请检查本地版本和运行环境。".into());
                }
            }
            Err(error) => {
                let message = if error.contains("private npm install did not produce command") {
                    "安装包缺少运行组件，请重新安装。"
                } else {
                    crate::request_error::RequestError::read(&error).title
                };
                eprintln!("智能体安装操作失败，{message}");
                self.error = Some(format!("安装操作失败，{message}"));
            }
            Ok(_) if self.checks.is_null() => self.error = Some("运行环境检测失败，请重试。".into()),
            Ok(_) if !ready => {
                self.error = Some("运行环境未就绪，请检查「设置 → 运行环境」。".into());
            }
            Ok(_) if !installed => {
                self.error = Some("未检测到完整的本地安装，请安装或修复此智能体。".into());
            }
            Ok(message) => self.message = message,
        }
    }
}

pub(super) fn agent_status(api: &Service, id: &str) -> Result<Value, String> {
    let status: Value = api.call("acp_get_agent_status", json!({"agentType":id}))?;
    if key(&status) != id || !status["enabled"].is_boolean() || !status["available"].is_boolean() {
        return Err("无法确认本地安装状态。".into());
    }
    Ok(status)
}
