use super::*;
use std::time::Duration;

#[derive(Default)]
pub(super) struct Account {
    pub(super) status: Value,
    pub(super) busy: bool,
    pub(super) advanced: bool,
    access: bool,
    recent: Option<Value>,
    pub(super) failed: bool,
    watcher: Option<Task<()>>,
    unsupported: bool,
    visible: bool,
    pub(super) ready: bool,
    recent_generation: u64,
}
const CONNECTING: Duration = Duration::from_millis(1500);
const RECHECK: Duration = Duration::from_secs(15);

impl Memory {
    pub(super) fn watch_cloud(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.account.visible = visible;
        if !visible || self.account.busy || self.account.unsupported {
            self.account.watcher.take();
            return;
        }
        if self.account.watcher.is_some() { return; }
        let api = self.api.clone();
        self.account.watcher = Some(cx.spawn(async move |view, cx| {
            loop {
                let status = api.read_async::<Value>(
                    cx.background_executor(), "account_memory", json!({"request":{"operation":"status"}}),
                ).await;
                let Ok(Some(wait)) = view.update(cx, |s, cx| s.cloud_result(status, cx)) else { break };
                cx.background_executor().timer(wait).await;
            }
        }));
    }

    fn cloud_result(&mut self, status: Result<Value, String>, cx: &mut Context<Self>) -> Option<Duration> {
        let first = !self.account.ready;
        self.account.ready = true;
        match status {
            Ok(data) => {
                if first || data != self.account.status || self.account.failed {
                    self.accept_cloud_status(data, cx);
                }
                Some(if self.account.status["state"] == "connecting" { CONNECTING } else { RECHECK })
            }
            Err(error) => {
                self.account.unsupported = error.contains(" · 501 · ");
                if !self.account.failed {
                    self.account.failed = true;
                    cx.notify();
                }
                (!self.account.unsupported).then_some(RECHECK)
            }
        }
    }

    fn accept_cloud_status(&mut self, status: Value, cx: &mut Context<Self>) {
        let previous = &self.account.status;
        let reload =
            previous["locked"] == true || (!previous.is_null() && previous["version"] != status["version"]);
        self.account.status = status;
        self.account.failed = false;
        if self.account.status["locked"] == true {
            self.account.recent = None;
            self.account.recent_generation += 1;
            self.entries = None;
            self.panels.clear();
            self.snapshot = Value::Null;
            self.flags = Value::Null;
            self.changed_documents = [false; 3];
            self.error = None;
        } else if reload && !self.entries.as_ref().is_some_and(|e| e.read(cx).editing()) {
            self.account.recent = None;
            self.changed(cx);
        }
        cx.notify();
    }

    pub(super) fn cloud_action(&mut self, request: Value, cx: &mut Context<Self>) {
        if self.cloud_busy(cx) {
            return;
        }
        if request["operation"] != "sync" && request["version"] != self.account.status["version"] {
            self.error = Some("账号记忆已更新，请重新确认。".into());
            cx.notify();
            return;
        }
        self.account.busy = true;
        self.account.watcher.take();
        self.error = None;
        let api = self.api.clone();
        let sync = request["operation"] == "sync";
        cx.spawn(async move |view, cx| {
            let result = cx.background_executor().spawn(async move {
                let answer = api.call::<Value>("account_memory", json!({"request":request}));
                if sync && answer.as_ref().err().map(String::as_str) == Some(MEMORY_RESTORE_REQUIRED) {
                    return api.call("account_memory", json!({"request":{"operation":"status"}}));
                }
                answer
            }).await;
            let _ = view.update(cx, |s, cx| {
                s.account.busy = false;
                s.watch_cloud(s.account.visible, cx);
                match result {
                    Ok(status) => {
                        s.accept_cloud_status(status, cx);
                        if s.account.status["locked"] != true {
                            s.changed(cx);
                        }
                    }
                    Err(_) => {
                        eprintln!("账号记忆更新未确认");
                        s.error = Some("未能更新账号记忆，请检查连接后刷新。".into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn access_view(&self, cx: &Context<Self>) -> Div {
        let mut body = v_flex().gap_2().py_2().border_t_1().border_color(Colors::get(cx).border).child(
            cloud_view::disclosure(
                ("memory-access", IconName::ShieldCheck.into(), "文档与智能体访问权限".into()),
                self.account.access,
                cx,
            )
            .on_click(cx.listener(|s, _, _, cx| {
                s.account.access = !s.account.access;
                cx.notify()
            })),
        );
        if !self.account.access {
            return body;
        }
        for field in ["access", "perAgent"] {
            let mut row = h_flex().gap_3().flex_wrap();
            for (index, (key, v)) in self.flags[field].as_object().into_iter().flatten().enumerate() {
                let name = if field == "access" {
                    label(&["documents", key, "label"])
                } else {
                    crate::session_manager::builtin_name(key).unwrap_or("其他智能体").into()
                };
                let key = key.clone();
                let switch = Switch::new((field, index))
                    .checked(v == true)
                    .accessibility_label(name.clone())
                    .disabled(self.saving || self.editing_entry(cx) || self.flags["enabled"] != true)
                    .on_click(cx.listener(move |s, on, _, cx| {
                        s.flags[field][&key] = json!(*on);
                        cx.notify()
                    }));
                row = row.child(h_flex().gap_2().text_sm().child(name).child(switch));
            }
            body = body.child(row);
        }
        body
    }
    fn toggle_recent(&mut self, cx: &mut Context<Self>) {
        self.account.recent_generation += 1;
        let generation = self.account.recent_generation;
        if self.account.recent.take().is_some() {
            cx.notify();
            return;
        }
        self.account.recent = Some(Value::Null);
        let task = self.api.read_async::<Value>(
            cx.background_executor(),
            "account_memory",
            json!({"request":{"operation":"recent"}}),
        );
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |s, cx| {
                if s.account.recent_generation == generation && s.account.recent.is_some() {
                    s.account.recent = Some(result.unwrap_or(Value::Bool(false)));
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn recent_work(&self, cx: &Context<Self>) -> Div {
        let view = v_flex().gap_1().border_b_1().border_color(Colors::get(cx).border).child(
            cloud_view::disclosure(
                (
                    "memory-recent",
                    crate::sidebar_controls::icon(include_bytes!("../assets/sidebar/History.svg"), 16.),
                    label(&["map", "recent"]),
                ),
                self.account.recent.is_some(),
                cx,
            )
                .on_click(cx.listener(|s, _, _, cx| s.toggle_recent(cx))),
        );
        let Some(items) = &self.account.recent else { return view };
        let Some(rows) = items.as_array() else {
            return view.child(if items.is_null() {
                "正在加载…"
            } else {
                "加载失败，请收起后重试。"
            });
        };
        if rows.is_empty() {
            return view.child("暂无近期任务");
        }
        let mut list = v_flex().id("recent-work-list").max_h(rems(15.)).overflow_y_scroll();
        for (i, chat) in rows.iter().enumerate() {
            let chat = chat.clone();
            let agent = crate::session_manager::builtin_name(chat["agent_type"].as_str().unwrap_or(""))
                .unwrap_or("智能体");
            let title = chat["title"].as_str().unwrap_or("未命名会话").to_owned();
            let date = chat["updated_at"].as_str()
                .and_then(|time| crate::relative_time::local_date_text(time, "%Y-%m-%d"));
            let state = match chat["status"].as_str().unwrap_or_default() {
                "completed" => Some("done"),
                "in_progress" => Some("active"),
                "pending_review" => Some("review"),
                "cancelled" => Some("cancelled"),
                _ => None,
            };
            let meta = [Some(agent.to_owned()), date, state.map(|key| label(&["map", key]))]
                .into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
            list = list.child(
                Button::new(("recent-memory", i))
                    .ghost()
                    .w_full()
                    .justify_start()
                    .accessibility_label(format!("{title}，{meta}"))
                    .tooltip(title.clone())
                    .child(div().min_w_0().flex_1().truncate().child(title))
                    .child(div().text_xs().text_color(Colors::get(cx).muted_fg).child(meta))
                    .on_click(cx.listener(move |s, _, w, cx| s.open_source(chat.clone(), w, cx))),
            );
        }
        view.child(list)
    }
}
