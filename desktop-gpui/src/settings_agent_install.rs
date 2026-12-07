use super::*;

impl Agents {
    pub(super) fn probe_runtime(&mut self, cx: &mut Context<Self>) {
        if self.agent().is_none_or(|a| a["distribution_type"] != "uvx") {
            return;
        }
        let agent = self.selected.clone();
        let task = self.api.read_async::<Value>(
            cx.background_executor(),
            "acp_preflight",
            json!({"agentType":agent,"forceRefresh":false}),
        );
        cx.spawn(async move |view, cx| {
            let Ok(checks) = task.await else {
                return;
            };
            let _ = view.update(cx, |s, cx| {
                if s.selected == agent && !s.busy {
                    s.checks = checks;
                    cx.notify();
                }
            });
        })
        .detach();
    }
    fn needs_uv(&self) -> bool {
        self.checks["checks"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|c| c["check_id"] == "uv_available" && c["status"] != "pass")
    }
    pub(super) fn install_action(
        &self,
        agent: &Value,
        cx: &App,
    ) -> Option<(&'static str, IconName)> {
        let distribution = agent["distribution_type"].as_str()?;
        if !matches!(distribution, "binary" | "npx" | "uvx") {
            return None;
        }
        if distribution != "uvx" && agent["available"] == false {
            return None;
        }
        if distribution == "uvx" && self.needs_uv() {
            return Some(("安装", IconName::Download));
        }
        if agent["installed_version"]
            .as_str()
            .unwrap_or_default()
            .is_empty()
        {
            return Some(("安装", IconName::Download));
        }
        let (state, _) = version_state(agent, cx);
        (state == "可升级"
            || (state == "状态未知"
                && agent["registry_version"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty())))
        .then_some(("升级", IconName::Wrench))
    }
    pub(super) fn install_selected(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.loading {
            return;
        }
        let Some(agent) = self.agent().cloned() else {
            return;
        };
        let Some((action, _)) = self.install_action(&agent, cx) else {
            return;
        };
        let needs_uv = agent["distribution_type"] == "uvx" && self.needs_uv();
        let task = uuid::Uuid::new_v4().to_string();
        let api = self.api.clone();
        let feed = self.install_feed.clone();
        self.busy = true;
        self.error = None;
        self.message.clear();
        cx.spawn_in(w, async move |view, cx| {
            event_feed::Feed::connect(&feed, &api, ("app://agent-install", Some(task.clone())), cx)
                .await;
            let result = cx
                .background_executor()
                .spawn(async move { install(&api, &agent, &task, action == "升级", needs_uv) })
                .await;
            let _ = feed.update(cx, |s, cx| {
                s.stop(cx);
                s.percent = 0;
            });
            let _ = view.update_in(cx, |s, w, cx| {
                s.busy = false;
                match result {
                    Ok(()) => {
                        s.message = format!("{action}已完成");
                        let _ = s.owner.update(cx, |owner, cx| owner.reload(cx));
                        s.load(w, cx);
                    }
                    Err(error) => {
                        eprintln!("智能体{action}失败：{error}");
                        s.error = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn install_progress(&self, cx: &App) -> Option<Div> {
        let progress = self.install_feed.read(cx).percent;
        if !self.busy || progress == 0 {
            return None;
        }
        let colors = Colors::get(cx);
        Some(
            v_flex()
                .gap_1()
                .text_xs()
                .line_height(rems(1.))
                .text_color(colors.muted_fg)
                .child(
                    h_flex()
                        .justify_between()
                        .child(crate::native_language::label("AcpAgentSettings",&["actions","downloading"]).unwrap_or("下载中"))
                        .child(format!("{progress}%")),
                )
                .child(
                    div()
                        .h(px(6.))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(colors.muted)
                        .child(
                            div()
                                .h_full()
                                .w(relative(progress as f32 / 100.))
                                .bg(colors.primary),
                        ),
                ),
        )
    }
}
fn install(
    api: &Service,
    agent: &Value,
    task: &str,
    upgrade: bool,
    needs_uv: bool,
) -> Result<(), String> {
    let id = key(agent);
    let common = json!({"agentType":id,"taskId":task});
    if agent["distribution_type"] == "binary" {
        if upgrade {
            api.call::<Value>("acp_clear_binary_cache", json!({"agentType":id}))?;
        }
        api.call::<Value>("acp_download_agent_binary", common)?;
    } else {
        if needs_uv {
            api.call::<Value>("acp_install_uv_tool", json!({"taskId":task}))?;
        }
        api.call::<Value>(
            "acp_prepare_npx_agent",
            json!({"agentType":id,"taskId":task,
            "registryVersion":agent["registry_version"],"cleanFirst":upgrade,"version":null}),
        )?;
    }
    Ok(())
}
