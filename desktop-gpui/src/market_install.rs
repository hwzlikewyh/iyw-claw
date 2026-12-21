use super::*;
use crate::workspace_settings::event_feed::Feed;
use serde::Deserialize;
#[path = "market_plan_view.rs"]
mod panel;

#[derive(Deserialize)]
pub(super) struct Agent {
    pub(super) agent_type: String,
    pub(super) name: String,
    pub(super) installed_version: Option<String>,
    enabled: bool,
}
pub(super) struct Plan {
    version: String,
    with_skills: bool,
    connectors: bool,
    done: bool,
    error: Option<String>,
}
impl Plan {
    fn new(version: &Value) -> Option<Self> {
        let components = version["plugin"]["components"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let includes = |kind: &str| components.iter().any(|c| c["type"] == kind);
        Some(Self {
            version: version["version"].as_str()?.to_owned(),
            with_skills: version["packageType"] != "plugin" || includes("skill"),
            connectors: includes("connector"),
            done: false,
            error: None,
        })
    }
}
impl Detail {
    pub(super) fn read_agents(&mut self, cx: &mut Context<Self>) {
        if self.reading_agents {
            return;
        }
        let Some(market) = self.market.upgrade() else { return };
        self.reading_agents = true;
        self.agents = None;
        let task =
            market
                .read(cx)
                .api
                .read_async::<Vec<Agent>>(cx.background_executor(), "acp_list_agents", json!({}));
        cx.spawn(async move |owner, cx| {
            let result = task.await;
            let _ = owner.update(cx, |s, cx| {
                s.reading_agents = false;
                s.agents = Some(result);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn install_targets(&self) -> Vec<String> {
        if !self.confirmation.as_ref().is_some_and(|p| p.with_skills) {
            return vec![];
        }
        self.agents
            .as_ref()
            .and_then(|v| v.as_ref().ok())
            .into_iter()
            .flatten()
            .filter(|v| v.enabled && v.installed_version.as_deref().is_some_and(|s| !s.is_empty()))
            .map(|v| v.agent_type.clone())
            .collect()
    }
    pub(super) fn install_footer(&self, cx: &Context<Self>) -> Div {
        let data = self.data.as_ref().unwrap_or(&Value::Null);
        let (action, blocked) = self.install_action(data);
        h_flex()
            .flex_shrink_0()
            .flex_wrap()
            .justify_end()
            .gap_2()
            .px_5()
            .py_3()
            .border_t_1()
            .border_color(Colors::get(cx).border)
            .when(self.installed, |row| {
                row.child(
                    Button::new("market-use")
                        .outline()
                        .rounded_full()
                        .h_9()
                        .label("用于当前对话")
                        .on_click(cx.listener(|s, _, w, cx| s.proceed(true, w, cx))),
                )
            })
            .when(self.installed || data["canManage"] == true, |row| {
                row.child(
                    Button::new("market-manage")
                        .ghost()
                        .h_9()
                        .rounded_full()
                        .label("管理")
                        .on_click(cx.listener(|s, _, w, cx| s.proceed(false, w, cx))),
                )
            })
            .child(
                Button::new("market-install")
                    .primary()
                    .h_9()
                    .rounded_full()
                    .px_3()
                    .min_w_24()
                    .label(action)
                    .disabled(blocked || self.confirmation.is_some())
                    .on_click(cx.listener(|s, _, w, cx| s.open_plan(w, cx))),
            )
    }

    fn open_plan(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.installing || self.confirmation.is_some() || self.loading {
            return;
        }
        let Some(data) = &self.data else { return };
        let Some(plan) = Plan::new(&data["currentVersion"]) else {
            return;
        };
        let Some(market) = self.market.upgrade() else { return };
        let Some(owner) = market.read(cx).owner.upgrade() else {
            return;
        };
        let body = cx.entity();
        let guard = cx.weak_entity();
        let modal = owner.update(cx, |s, cx| {
            s.open_native_dialog(
                (
                    DialogLayout::MarketInstall,
                    "安装计划",
                    Rc::new(move |_, cx| body.update(cx, |s, cx| s.plan_view(cx).into_any_element())),
                    Rc::new(move |cx| guard.upgrade().is_none_or(|s| !s.read(cx).installing)),
                ),
                w,
                cx,
            )
        });
        let detail = cx.entity();
        let weak = cx.weak_entity();
        modal.update(cx, |state, cx| {
            state.backdrop_closable = false;
            cx.observe(&detail, |_, _, cx| cx.notify()).detach();
            cx.on_release(move |_, cx| {
                let _ = weak.update(cx, |s, cx| {
                    s.confirmation = None;
                    s.install_modal = None;
                    cx.notify();
                });
            })
            .detach();
        });
        if plan.with_skills {
            self.read_agents(cx);
        }
        self.install_modal = Some(modal.downgrade());
        self.confirmation = Some(plan);
        cx.notify();
    }

    fn start_install(&mut self, cx: &mut Context<Self>) {
        let Some(plan) = self.confirmation.as_ref() else { return };
        let targets = self.install_targets();
        if self.installing || plan.done || (plan.with_skills && targets.is_empty()) {
            return;
        }
        let Some(modal) = self.install_modal.as_ref().and_then(|w| w.upgrade()) else {
            return;
        };
        if modal.read(cx).is_closing() {
            return;
        }
        let Some(market) = self.market.upgrade() else { return };
        let api = market.read(cx).api.clone();
        let version = plan.version.clone();
        let task = uuid::Uuid::new_v4().to_string();
        let request = json!({"id":self.item.id,"version":version,"agentTypes":targets,"taskId":task});
        let feed = cx.new(|_| Feed::default());
        cx.observe(&feed, |_, _, cx| cx.notify()).detach();
        self.progress = Some(feed.clone());
        self.installing = true;
        if let Some(plan) = self.confirmation.as_mut() {
            plan.error = None;
        }
        cx.spawn(async move |view, cx| {
            Feed::connect_progress(&feed, &api, format!("skill-market://install-progress/{task}"), cx).await;
            let result = api
                .read_async::<Value>(cx.background_executor(), "skill_market_install", request)
                .await;
            let _ = feed.update(cx, |s, cx| s.stop(cx));
            let _ = view.update(cx, |s, cx| {
                s.installing = false;
                s.progress = None;
                match result {
                    Ok(_) => s.installed_version(version, cx),
                    Err(e) => {
                        eprintln!("市场安装未完成，类型={}", s.item.section);
                        if let Some(plan) = s.confirmation.as_mut() {
                            plan.error =
                                Some(crate::request_error::sanitize(e.splitn(3, " · ").last().unwrap_or(&e)));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn installed_version(&mut self, version: String, cx: &mut Context<Self>) {
        if let Some(plan) = self.confirmation.as_mut() {
            plan.done = true;
        }
        self.installed = true;
        self.item.installed = Some(version.clone());
        self.item.status = if self.item.version == version {
            None
        } else {
            Some("已安装其他版本")
        };
        let _ = self.market.update(cx, |market, cx| {
            if let Some(row) = market
                .items
                .iter_mut()
                .find(|row| row.id == self.item.id && row.section == self.item.section)
            {
                *row = self.item.clone();
            }
            cx.notify();
        });
    }
    fn progress_view(&self, cx: &App) -> Div {
        let Some(feed) = &self.progress else {
            return div().child("正在准备…");
        };
        let value = &feed.read(cx).value;
        let label = match value["phase"].as_str() {
            Some("verifying") => "正在校验",
            Some("installing") => "正在安装",
            _ => "正在下载",
        };
        let done = value["receivedBytes"].as_u64().unwrap_or(0);
        let total = value["totalBytes"].as_u64().unwrap_or(0);
        if total == 0 {
            return div().child(label);
        }
        let part = (done as f32 / total as f32).min(1.);
        v_flex().gap_1().child(format!("{label} {:.0}%", 100. * part)).child(
            div()
                .h(px(6.))
                .rounded_full()
                .overflow_hidden()
                .bg(Colors::get(cx).muted)
                .child(div().h_full().w(relative(part)).bg(Colors::get(cx).primary)),
        )
    }
    fn install_action(&self, data: &Value) -> (&'static str, bool) {
        let version = &data["currentVersion"];
        let action = if !self.installed {
            "安装"
        } else if self.item.installed.as_deref() == version["version"].as_str() {
            "重新安装"
        } else {
            "安装所选版本"
        };
        let blocked = self.loading
            || version["status"] != "ready"
            || version["version"].as_str().is_none()
            || data["compatibility"] == "incompatible"
            || data["installState"] == "blocked";
        (action, blocked)
    }
}
