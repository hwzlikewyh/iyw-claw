use crate::{service::Service, workspace::Workspace, workspace_settings::preferences::Preferences};
use gpui_kit::*;
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

#[derive(Default)]
pub(crate) struct HiddenWatch {
    jobs: HashMap<String, Delivery>,
}
struct Delivery {
    stop: Arc<AtomicBool>,
    _task: Task<()>,
}
impl Drop for Delivery {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
impl Workspace {
    pub(crate) fn sync_task_notifications(&mut self, cx: &mut Context<Self>) {
        if self.visible || !Preferences::current(cx).task_notifications {
            self.notifications.jobs.clear();
            return;
        }
        let Some(api) = &self.api else {
            return;
        };
        let open = self
            .tabs
            .observed_connections()
            .filter_map(|(id, key)| {
                let chat = self
                    .tabs
                    .contexts
                    .get(&id)
                    .map(|(_, chat)| chat)
                    .or_else(|| self.selected.as_ref().filter(|s| s.id == id))?;
                let project = self
                    .projects
                    .iter()
                    .find(|p| p.id == chat.folder_id && p.kind != "chat")
                    .map(|p| p.name.clone());
                Some((key.to_owned(), (chat.agent_type.clone(), project)))
            })
            .collect::<HashMap<_, _>>();
        self.notifications
            .jobs
            .retain(|key, _| open.contains_key(key));
        for (key, display) in open {
            if !self.notifications.jobs.contains_key(&key) {
                let job = Delivery::start(api.clone(), (key.clone(), display), cx);
                self.notifications.jobs.insert(key, job);
            }
        }
    }
}
type Display = (String, Option<String>);
impl Delivery {
    fn start(api: Service, (key, display): (String, Display), cx: &mut Context<Workspace>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = stop.clone();
        let (send, recv) = async_channel::bounded(16);
        let worker = cx.background_executor().spawn(async move {
            // 先订阅取得基线，只投递隐藏期间的新事件。后台等待事件，UI 不随超时刷新。
            let mut cursor = None;
            loop {
                if cancelled.load(Ordering::Acquire) {
                    break;
                }
                let Ok(mut events) = api.event_stream(&key, cursor) else {
                    break;
                };
                let mut detached = false;
                while !cancelled.load(Ordering::Acquire) {
                    let Ok(frames) = events.read_batch().await else {
                        break;
                    };
                    for frame in frames {
                        match frame["type"].as_str() {
                            Some("snapshot") => cursor = frame["event_seq"].as_u64(),
                            Some("event") => deliver(&frame["envelope"], &mut cursor, &send),
                            Some("replay") => {
                                for item in frame["events"].as_array().into_iter().flatten() {
                                    deliver(item, &mut cursor, &send);
                                }
                            }
                            Some("detached") => detached = true,
                            _ => {}
                        }
                    }
                    if detached {
                        break;
                    }
                }
                if detached || cancelled.load(Ordering::Acquire) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(750));
            }
        });
        let task = cx.spawn(async move |view, cx| {
            while let Ok((tag, detail)) = recv.recv().await {
                if view
                    .update(cx, |s, cx| {
                        if !s.visible && Preferences::current(cx).task_notifications {
                            notify(&display, tag, detail, cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
            worker.await;
        });
        Self { stop, _task: task }
    }
}
type Notice = (String, Option<String>);
fn deliver(event: &Value, cursor: &mut Option<u64>, send: &async_channel::Sender<Notice>) {
    let Some(seq) = event["seq"].as_u64() else {
        return;
    };
    if cursor.is_some_and(|old| old >= seq) {
        return;
    }
    *cursor = Some(seq);
    let key = event["connection_id"].as_str().unwrap_or_default();
    let tag = format!("task-{key}-{seq}");
    if event["type"] == "turn_complete" && event["stop_reason"] == "end_turn" {
        let _ = send.send_blocking((tag, None));
    } else if event["type"] == "background_activity" {
        for (index, item) in event["settled"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let status = item["status"].as_str().unwrap_or_default();
            let body = item["summary"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    if crate::native_language::english() {
                        format!("Background task finished ({status})")
                    } else {
                        format!("后台任务已结束（{status}）")
                    }
                });
            let _ = send.send_blocking((format!("{tag}-{index}"), Some(body)));
        }
    }
}
fn notify((agent, folder): &Display, tag: String, detail: Option<String>, cx: &App) {
    let name = crate::session_manager::builtin_name(agent).unwrap_or(agent);
    #[cfg(windows)]
    let app = crate::desktop_brand::name();
    #[cfg(not(windows))]
    let app = "原助理";
    let title = folder
        .as_ref()
        .map_or_else(|| app.to_owned(), |folder| format!("{folder} - {app}"));
    let body = detail.map_or_else(
        || {
            if crate::native_language::english() {
                format!("{name} finished responding")
            } else {
                format!("{name} 已完成响应")
            }
        },
        |msg| format!("{name}: {msg}"),
    );
    cx.show_system_notification(SystemNotification {
        tag: tag.into(),
        title: title.into(),
        body: body.into(),
        actions: vec![],
    });
}
