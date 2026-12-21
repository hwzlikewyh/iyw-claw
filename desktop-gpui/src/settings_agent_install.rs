use super::actions::agent_status;
use super::*;

impl Agents {
    pub(super) fn probe_runtime(&mut self, cx: &mut Context<Self>) {
        if self.agent().is_none_or(|a| a["distribution_type"] != "uvx") {
            return;
        }
        let agent = self.selected.clone();
        let generation = self.generation;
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
                if s.selected == agent && s.generation == generation && !s.busy {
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
            if distribution == "npx" && self.repair_version().is_some() {
                return Some(("修复", IconName::Wrench));
            }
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
    pub(super) fn install_label(&self, agent: &Value, enabled: bool) -> &'static str {
        if enabled {
            return "已启用";
        }
        if agent["installed_version"].as_str().is_some_and(|v| !v.is_empty()) {
            return "已停用";
        }
        if key(agent) == self.selected && agent["distribution_type"] == "npx" && self.repair_version().is_some() {
            return "待修复";
        }
        "未安装"
    }
    fn repair_version(&self) -> Option<&str> {
        self.inventory()["activeVersion"]
            .as_str()
            .filter(|version| !version.is_empty() && self.installed(version))
    }
    pub(super) fn install_selected(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.loading || self.loading_version {
            return;
        }
        let Some(agent) = self.agent().cloned() else {
            return;
        };
        let Some((action, _)) = self.install_action(&agent, cx) else {
            return;
        };
        let request = InstallRequest {
            task: uuid::Uuid::new_v4().to_string(),
            action,
            needs_uv: agent["distribution_type"] == "uvx" && self.needs_uv(),
            repair: self.repair_version()
                .filter(|_| action == "修复")
                .map(str::to_owned),
        };
        let api = self.api.clone();
        let feed = self.install_feed.clone();
        self.busy = true;
        self.error = None;
        self.message.clear();
        cx.spawn_in(w, async move |view, cx| {
            let event = ("app://agent-install", Some(request.task.clone()));
            event_feed::Feed::connect(&feed, &api, event, cx).await;
            let result = cx
                .background_executor()
                .spawn(async move { install(&api, &agent, request) })
                .await;
            let _ = feed.update(cx, |s, cx| {
                s.stop(cx);
                s.percent = 0;
            });
            let _ = view.update_in(cx, |s, _, cx| s.check_selected(result, cx));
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
struct InstallRequest {
    task: String,
    action: &'static str,
    needs_uv: bool,
    repair: Option<String>,
}

fn install(api: &Service, agent: &Value, request: InstallRequest) -> Result<String, String> {
    let id = key(agent);
    let task = request.task;
    let upgrade = request.action == "升级";
    if agent["distribution_type"] == "binary" {
        if upgrade {
            api.call::<Value>("acp_clear_binary_cache", json!({"agentType":id}))?;
        }
        api.call::<Value>("acp_download_agent_binary", json!({"agentType":id,"taskId":task}))?;
    } else {
        if agent["distribution_type"] == "npx" {
            let live = agent_status(api, id)?;
            // 其他窗口可能已完成安装。旧的修复按钮也不能覆盖刚切换的版本。
            if live["installed_version"] != agent["installed_version"] {
                return Ok("本地版本已变化，已重新检测。".into());
            }
        }
        if request.needs_uv {
            api.call::<Value>("acp_install_uv_tool", json!({"taskId":task}))?;
        }
        api.call::<Value>(
            "acp_prepare_npx_agent",
            json!({"agentType":id,"taskId":task,
            "registryVersion":agent["registry_version"],"cleanFirst":upgrade,"version":request.repair}),
        )?;
    }
    Ok(format!("{}已完成", request.action))
}
