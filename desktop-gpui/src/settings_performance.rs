use super::*;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    switch::Switch,
    Disableable, Sizable,
};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
#[path = "performance_data.rs"]
mod data;
#[path = "performance_view.rs"]
mod presentation;
#[path = "performance_buffers.rs"]
mod buffers;
#[cfg(windows)]
#[path = "performance_desktop.rs"]
mod desktop;
#[path = "performance_groups.rs"]
mod process_groups;
#[path = "performance_children.rs"]
mod children;
use data::{Group, Stats};

#[derive(Deserialize)]
struct IdleLimit {
    max_idle_connections: Option<u32>,
}
pub(super) struct Performance {
    api: Service,
    stats: Option<Stats>,
    groups: Vec<Group>,
    expanded: HashSet<String>,
    ending: HashSet<String>,
    loading: bool,
    error: Option<String>,
    updated: String,
    auto_enabled: bool,
    auto: Option<Task<()>>,
    limit: Entity<InputState>,
    unlimited: bool,
    limit_loaded: bool,
    saved_limit: Option<u32>,
    saving: bool,
    limit_error: Option<String>,
    feedback: Option<String>,
}
impl Performance {
    pub fn new(api: Service, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let limit = cx.new(|cx| InputState::new(w, cx));
        cx.subscribe(&limit, |s: &mut Self, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                s.feedback = None;
                s.limit_error = None;
                cx.notify();
            }
        }).detach();
        let mut s = Self {
            api,
            stats: None,
            groups: vec![],
            expanded: HashSet::new(),
            ending: HashSet::new(),
            loading: false,
            error: None,
            updated: String::new(),
            auto_enabled: false,
            auto: None,
            limit,
            unlimited: false,
            limit_loaded: false,
            saved_limit: None,
            saving: false,
            limit_error: None,
            feedback: None,
        };
        cx.observe_window_visibility(w, |s: &mut Self, visibility, w, cx| {
            if s.auto_enabled {
                s.sync_auto_timer(visibility.is_visible(), w, cx);
                if visibility.is_visible() {
                    s.fetch(cx);
                }
            }
        }).detach();
        s.fetch(cx);
        s.read_limit(w, cx);
        s
    }
    fn fetch(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.error = None;
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    #[cfg(windows)]
                    let sample = desktop::Sample::start();
                    let stats: Stats = api.call("get_performance_stats", json!({}))?;
                    #[cfg(windows)]
                    let stats = {
                        let mut stats = stats;
                        if let Some(start) = sample { start.merge(&mut stats); }
                        stats
                    };
                    let groups = stats.groups();
                    Ok::<_, String>((stats, groups))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.loading = false;
                match result {
                    Ok((stats, groups)) => {
                        s.expanded.retain(|id| groups.iter().any(|g| g.id == *id)
                            || stats.processes.iter().any(|p| *id == format!("child-{}", p.pid)));
                        s.groups = groups;
                        s.stats = Some(stats);
                        s.updated = local_time();
                    }
                    Err(e) => s.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn auto_refresh(&mut self, enabled: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.auto_enabled = enabled;
        self.sync_auto_timer(enabled && w.is_visible(), w, cx);
        cx.notify();
    }
    fn sync_auto_timer(&mut self, visible: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.auto.take();
        if visible {
            self.auto = Some(cx.spawn_in(w, async move |view, cx| loop {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                if view
                    .update_in(cx, |s, w, cx| {
                        if w.is_visible() {
                            s.fetch(cx)
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }));
        }
    }
    fn read_limit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let limit = cx
                .background_executor()
                .spawn(async move { api.call("get_idle_agent_settings", json!({})) })
                .await;
            let _ = view.update_in(cx, |s, w, cx| s.apply_limit(limit, w, cx));
        })
        .detach();
    }
    fn apply_limit(
        &mut self,
        result: Result<IdleLimit, String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.saving = false;
        match result {
            Ok(limit) => {
                self.limit_loaded = true;
                self.saved_limit = limit.max_idle_connections;
                self.limit_error = None;
                self.unlimited = limit.max_idle_connections.is_none();
                self.limit.update(cx, |f, cx| {
                    f.set_value(
                        limit
                            .max_idle_connections
                            .map(|n| n.to_string())
                            .unwrap_or_default(),
                        w,
                        cx,
                    )
                });
            }
            Err(e) => self.limit_error = Some(e),
        }
        cx.notify();
    }
    fn limit_changed(&self, cx: &App) -> bool {
        if self.unlimited {
            return self.saved_limit.is_some();
        }
        let current = self.limit.read(cx).value();
        current.trim().parse::<u32>().map_or(true, |n| Some(n) != self.saved_limit)
    }

    fn save_limit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving || !self.limit_loaded || !self.limit_changed(cx) {
            return;
        }
        let value = if self.unlimited {
            None
        } else {
            let Ok(n) = self.limit.read(cx).value().trim().parse::<u32>() else {
                self.limit_error = Some("请输入非负整数".into());
                cx.notify();
                return;
            };
            Some(n)
        };
        self.saving = true;
        self.feedback = None;
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call(
                        "set_idle_agent_settings",
                        json!({"settings":{"max_idle_connections":value}}),
                    )
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                if result.is_ok() {
                    s.feedback = Some("空闲 Agent 设置已生效".into());
                }
                s.apply_limit(result, w, cx);
            });
        })
        .detach();
        cx.notify();
    }
    fn end_session(&mut self, id: String, cx: &mut Context<Self>) {
        if !self.stats.as_ref().is_some_and(|v| {
            v.agent_sessions
                .iter()
                .any(|s| s.connection_id == id && s.can_end)
        }) || !self.ending.insert(id.clone())
        {
            return;
        }
        let api = self.api.clone();
        let key = id.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<bool>("end_agent_runtime_session", json!({"connectionId":key}))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.ending.remove(&id);
                s.feedback = Some(match result {
                    Ok(true) => "运行会话已结束，对话历史仍保留".into(),
                    Ok(false) => "会话状态已变化，未结束".into(),
                    Err(e) => e,
                });
                s.fetch(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
#[cfg(windows)]
fn local_time() -> String {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(time: *mut [u16; 8]);
    }
    let mut time = [0u16; 8];
    unsafe {
        GetLocalTime(&mut time);
    }
    format!("{:02}:{:02}:{:02}", time[4], time[5], time[6])
}
#[cfg(not(windows))]
fn local_time() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!(
        "{:02}:{:02}:{:02} UTC",
        secs / 3600 % 24,
        secs / 60 % 60,
        secs % 60
    )
}
