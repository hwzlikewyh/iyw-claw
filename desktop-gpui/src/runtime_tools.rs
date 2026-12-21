use crate::{appearance::Colors, service::Service};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        h_flex, v_flex, Disableable, Icon, Sizable, WindowExt,
    },
    prelude::FluentBuilder,
    *,
};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct Snapshot {
    tasks: Vec<BackgroundTask>,
}

#[derive(Deserialize)]
struct BackgroundTask {
    id: String,
    native_id: String,
    title: String,
    kind: String,
    status: String,
    updated_at: String,
    actions: Vec<String>,
    background: Option<Background>,
}

#[derive(Deserialize)]
struct Background {
    task_type: String,
    #[serde(default)]
    ambient: bool,
    persistent: Option<bool>,
}

#[derive(Clone, PartialEq)]
struct Target {
    task_id: String,
    native_id: String,
    updated_at: String,
}

impl BackgroundTask {
    fn visible(&self) -> bool {
        matches!(self.kind.as_str(), "background" | "monitor")
            && matches!(
                self.status.as_str(),
                "running" | "starting" | "waiting" | "unknown" | "active"
            )
            && self.background.as_ref().is_none_or(|b| !b.ambient)
    }

    fn target(&self) -> Option<Target> {
        (self.visible()
            && self.status == "running"
            && !self.native_id.is_empty()
            && self.actions.iter().any(|a| a == "stop"))
        .then(|| Target {
            task_id: self.id.clone(),
            native_id: self.native_id.clone(),
            updated_at: self.updated_at.clone(),
        })
    }

    fn kind_name(&self) -> &'static str {
        match self.background.as_ref() {
            Some(bg) if bg.task_type == "terminal" => "长命令",
            Some(bg) if bg.persistent == Some(true) => "持续监听",
            _ if self.kind == "monitor" => "监听",
            _ => "后台工具",
        }
    }
}

struct ToolPanel {
    api: Service,
    connection: String,
    items: Vec<BackgroundTask>,
    confirm: Option<Target>,
    request: Option<Task<()>>,
    error: Option<String>,
    notice: Option<String>,
}

pub(crate) fn open((api, connection): (Service, String), w: &mut Window, cx: &mut App) {
    let panel = cx.new(|cx| {
        let mut panel = ToolPanel {
            api,
            connection,
            items: vec![],
            request: None,
            confirm: None,
            error: None,
            notice: None,
        };
        panel.refresh(None, cx);
        panel
    });
    w.open_dialog(cx, move |dialog, w, _| {
        dialog
            .entrance(crate::motion::FORM_ENTRANCE)
            .centered()
            .title("后台工具")
            .w(px(540.).min(w.viewport_size().width - px(32.)))
            .rounded(px(12.))
            .child(panel.clone())
    });
}

fn sync(
    api: &Service,
    connection: &str,
    stop: Option<Target>,
) -> Result<(Vec<BackgroundTask>, Option<String>), String> {
    let snapshot: Snapshot = api.call("acp_runtime_tasks", json!({"connectionId":connection}))?;
    let Some(target) = stop else {
        return Ok((snapshot.tasks, None));
    };
    // 控制前重新核对当前连接的任务 ID、运行时 ID、状态和时间。终端编号不是系统 PID。
    if !snapshot
        .tasks
        .iter()
        .any(|item| item.target().as_ref() == Some(&target))
    {
        return Ok((
            snapshot.tasks,
            Some("任务状态已变化，未发送停止请求。".into()),
        ));
    }
    let updated: Snapshot = api.call(
        "acp_control_runtime_task",
        json!({
            "connectionId":connection,
            "request":{"task_id":target.task_id, "native_id":target.native_id, "action":"stop"}
        }),
    )?;
    let stopped = updated.tasks.iter().any(|item| {
        item.id == target.task_id && item.native_id == target.native_id && item.status == "stopped"
    });
    let text = if stopped {
        "任务已停止"
    } else {
        "运行时尚未确认停止，请刷新查看。"
    };
    Ok((updated.tasks, Some(text.into())))
}

impl ToolPanel {
    fn refresh(&mut self, stop: Option<Target>, cx: &mut Context<Self>) {
        if self.request.is_some() {
            return;
        }
        let connection = self.connection.clone();
        let api = self.api.clone();
        self.confirm = None;
        self.error = None;
        self.notice = None;
        self.request = Some(cx.spawn(async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { sync(&api, &connection, stop) })
                .await;
            let _ = owner.update(cx, |s, cx| {
                s.request = None;
                match result {
                    Ok((mut items, notice)) => {
                        items.retain(BackgroundTask::visible);
                        items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
                        s.items = items;
                        s.notice = notice;
                    }
                    Err(_) => {
                        s.items.clear();
                        s.error = Some("无法确认任务状态，请刷新或重新连接会话。".into());
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

#[path = "runtime_tools_view.rs"]
mod view;

impl crate::workspace::Workspace {
    pub(crate) fn tool_tasks_trigger(&self, cx: &Context<Self>) -> Option<Button> {
        let agent = &self.selected.as_ref()?.agent_type;
        if !matches!(agent.as_str(), "codex" | "claude_code") {
            return None;
        }
        let connection = self.connection.clone()?;
        let count = self.tasks.background;
        let hint = if count > 0 {
            format!("后台工具 · {count} 个任务尚未结束")
        } else {
            "后台工具".into()
        };
        Some(
            Button::new("conversation-background-tools")
                .ghost()
                .xsmall()
                .h_7()
                .min_w_7()
                .rounded(px(6.))
                .accessibility_label(hint.clone())
                .tooltip(hint)
                .icon(Icon::from(IconName::Terminal).size(px(15.)))
                .when(count > 0, |b| {
                    b.label(count.to_string())
                        .text_color(Colors::get(cx).primary_text())
                })
                .on_click(cx.listener(move |s, _, w, cx| {
                    if s.connection.as_deref() == Some(&connection) {
                        if let Some(api) = s.api.clone() {
                            open((api, connection.clone()), w, cx);
                        }
                    }
                })),
        )
    }
}
