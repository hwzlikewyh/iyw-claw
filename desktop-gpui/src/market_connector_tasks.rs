use super::*;
use serde::Deserialize;
use gpui_kit::component::ActiveTheme;
use std::time::Duration;

const POLL_ACTIVE: Duration = Duration::from_secs(1);
const POLL_IDLE: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(super) struct Installs {
    pub(super) latest: Vec<Install>,
    watch: Option<Task<()>>,
    pub(super) loaded: bool,
    pub(super) error: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(super) struct Install {
    pub(super) id: String,
    pub(super) server_id: String,
    pub(super) option_id: Option<String>,
    pub(super) phase: String,
    pub(super) cancellable: bool,
    pub(super) error: Option<String>,
    received_bytes: u64,
    total_bytes: Option<u64>,
}

impl Install {
    pub(super) fn active(&self) -> bool {
        !matches!(self.phase.as_str(), "completed" | "cancelled" | "failed" | "interrupted")
    }
    pub(super) fn label(&self) -> String {
        let label = match self.phase.as_str() {
            "checking_cache" => "正在检查已下载文件",
            "downloading" => "正在下载组件",
            "verifying" => "正在校验组件",
            "extracting" => "正在准备组件文件",
            "committing" => "正在保存连接配置",
            "cancelling" => "正在取消安装",
            "completed" => "连接配置已保存",
            "cancelled" => "安装已取消",
            "failed" => "安装失败 · 可以重试",
            "interrupted" => "安装曾中断 · 请核对已安装项后重试",
            _ => "正在准备安装",
        };
        if self.phase == "downloading" {
            if let Some(total) = self.total_bytes.filter(|v| *v > 0) {
                let percent = self.received_bytes.saturating_mul(100) / total;
                return format!("{label} · {}%", percent.min(100));
            }
        }
        label.into()
    }
}

impl Market {
    pub(super) fn sync_connector_poll(&mut self, visible: bool, cx: &mut Context<Self>) {
        if !visible {
            self.installs.watch = None;
        } else if self.section == "connectors" || self.installs.latest.iter().any(Install::active) {
            self.poll_installs(cx);
        }
    }

    pub(super) fn poll_installs(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        self.installs.watch = Some(cx.spawn(async move |page, cx| {
            loop {
                let result = api.read_async::<Vec<Install>>(cx.background_executor(), "mcp_market_install_list", json!({})).await;
                let Ok(wait) = page.update(cx, |m, cx| m.accept_installs(result, cx)) else { break };
                let Some(delay) = wait else { break };
                cx.background_executor().timer(delay).await;
                let Ok(visible) = page.update(cx, |s, cx| s.owner.upgrade().is_some_and(|w| w.read(cx).visible))
                    else { break };
                if !visible { break; }
            }
        }));
    }

    fn accept_installs(&mut self, result: Result<Vec<Install>, String>, cx: &mut Context<Self>) -> Option<Duration> {
        let mut tasks = match result {
            Ok(tasks) => tasks,
            Err(error) => {
                let error = crate::request_error::sanitize(&error);
                if self.installs.error.as_ref() != Some(&error) {
                    self.installs.error = Some(error);
                    cx.notify();
                }
                return self.installs.latest.iter().any(Install::active).then_some(POLL_IDLE);
            }
        };
        let mut seen = HashSet::new();
        tasks.retain(|task| seen.insert(task.server_id.clone()));
        let active = tasks.iter().any(Install::active);
        let recovered = self.installs.error.take().is_some();
        let mut changed = false;
        if !self.installs.loaded || self.installs.latest != tasks || recovered {
            for task in &tasks {
                if task.phase == "completed" && self.installs.latest.iter().any(|old| old.id == task.id && old.active()) {
                    changed = true;
                    self.connector_ids.insert(task.server_id.clone());
                }
            }
            self.installs.latest = tasks;
            self.installs.loaded = true;
            cx.notify();
        }
        if changed && self.section == "connectors" && self.local_inventory() { self.refresh_inventory(cx); }
        if active { Some(POLL_ACTIVE) } else if self.section == "connectors" { Some(POLL_IDLE) } else { None }
    }

    pub(super) fn update_task(&mut self, task: Install, cx: &mut Context<Self>) {
        if task.phase == "completed" { self.connector_ids.insert(task.server_id.clone()); }
        self.installs.latest.retain(|row| row.server_id != task.server_id);
        self.installs.latest.insert(0, task);
        self.poll_installs(cx);
        cx.notify();
    }

    pub(super) fn task_list(&self, cx: &Context<Self>) -> Option<Div> {
        if self.section != "connectors" { return None; }
        if let Some(error) = &self.installs.error {
            return Some(h_flex().gap_2().text_sm().child(error.clone()).child(
                Button::new("reload-installs").outline().small().label("重试")
                    .on_click(cx.listener(|m, _, _, cx| m.poll_installs(cx)))));
        }
        let mut tasks = self.installs.latest.iter().filter(|t| t.active() || matches!(t.phase.as_str(), "failed" | "interrupted")).peekable();
        tasks.peek()?;
        let mut list = v_flex().gap_2().text_sm().child("安装任务");
        for (index, task) in tasks.enumerate() {
            let item = self.items.iter().find(|v| v.section == "connectors" && v.id == task.server_id)
                .cloned().unwrap_or_else(|| Item {
                    id: task.server_id.clone(), name: task.server_id.clone(), source: "provider:iyw_gateway".into(),
                    source_name: "官方市场".into(), section: "connectors", ..Default::default()
                });
            let label = format!("{} · {}", item.name, task.label());
            list = list.child(h_flex().gap_3().rounded(px(8.)).border_1().border_color(cx.theme().border).p_3()
                .child(div().flex_1().min_w_0().truncate().child(label))
                .child(Button::new(("open-install",index)).outline().small().rounded_full().label("查看安装")
                    .on_click(cx.listener(move |m, _, w, cx| m.show_detail(&item, w, cx)))));
        }
        Some(list)
    }
}
