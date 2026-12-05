use super::*;
use crate::service::{Conversation, Project};

impl Automations {
    pub(super) fn confirm(
        &mut self,
        request: (&'static str, Value, String),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.confirmation = Some(request);
        self.retry_choices = self
            .confirmation
            .as_ref()
            .filter(|r| r.0 == "automation_retry_runs")
            .and_then(|r| r.1["runIds"].as_array())
            .into_iter()
            .flatten()
            .filter_map(Value::as_i64)
            .map(|id| id as i32)
            .collect();
        self.restore_focus = w.focused(cx);
        w.focus(&self.confirm_focus, cx);
        cx.notify();
    }
    pub(super) fn dismiss_confirmation(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.confirmation = None;
        self.notification = None;
        if let Some(focus) = self.restore_focus.take() {
            w.focus(&focus, cx);
        }
        cx.notify();
    }
    pub(super) fn perform(&mut self, cmd: &'static str, args: Value, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let api = self.api.clone();
        eprintln!("定时任务操作开始：{cmd}");
        cx.spawn(async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>(cmd, args) })
                .await;
            let _ = owner.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(_) => {
                        s.confirmation = None;
                        s.notice = Some("操作已完成".into());
                        s.reload(cx);
                    }
                    Err(error) => {
                        eprintln!("定时任务操作失败 {cmd}：{error}");
                        s.error = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn finish_conversation(
        &mut self,
        result: Result<(Project, Conversation), String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = false;
        match result {
            Ok((folder, chat)) => {
                let opened = self
                    .owner
                    .update(cx, |o, cx| {
                        if o.busy || o.pending {
                            return false;
                        }
                        o.show_sidebar_session(folder, chat, w, cx);
                        true
                    })
                    .unwrap_or(false);
                if !opened {
                    self.error = Some("当前会话正在提交，请稍后重试".into());
                }
            }
            Err(error) => {
                eprintln!("打开自动化会话失败：{error}");
                self.error = Some(error);
            }
        }
        cx.notify();
    }
    pub(super) fn open_conversation(
        &mut self,
        conversation: i32,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        if self
            .owner
            .upgrade()
            .is_none_or(|o| o.read(cx).busy || o.read(cx).pending)
        {
            self.error = Some("当前会话正在提交，请稍后重试".into());
            cx.notify();
            return;
        }
        let api = self.api.clone();
        self.busy = true;
        self.error = None;
        cx.spawn_in(w, async move |page, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let detail: Value = api.call(
                        "get_folder_conversation",
                        json!({"conversationId":conversation}),
                    )?;
                    let chat: Conversation = serde_json::from_value(detail["summary"].clone())
                        .map_err(|e| e.to_string())?;
                    let command = if chat.kind == "chat" {
                        "get_folder"
                    } else {
                        "open_folder_by_id"
                    };
                    let folder: Project = api.call(command, json!({"folderId":chat.folder_id}))?;
                    Ok::<_, String>((folder, chat))
                })
                .await;
            let _ = page.update_in(cx, |s, w, cx| {
                s.finish_conversation(result, w, cx);
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn related_run(&mut self, run_id: i32, cx: &mut Context<Self>) {
        let api = self.api.clone();
        cx.spawn(async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(
                    async move { api.call::<Value>("automation_get_run", json!({"runId":run_id})) },
                )
                .await;
            let _ = owner.update(cx, |s, cx| {
                match result {
                    Ok(run) => {
                        s.runs = vec![run];
                        s.total = 1;
                        s.offset = 0;
                        s.notice = Some("正在查看关联运行记录".into());
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn confirmation_view(&self, cx: &Context<Self>) -> Option<Div> {
        let (cmd, args, description) = self.confirmation.clone()?;
        let c = Colors::get(cx);
        let card = v_flex()
            .w(px(420.))
            .max_w_full()
            .p_6()
            .gap_4()
            .rounded(px(16.))
            .bg(c.panel)
            .child(text(description))
            .when(cmd == "automation_retry_runs", |v| {
                v.child(self.retry_selections(&args, cx))
            })
            .when_some(self.error.clone(), |v, e| {
                v.child(div().text_color(c.danger()).child(text(e)))
            })
            .child(self.confirmation_controls((cmd, args), cx));
        Some(self.task_overlay(card, cx))
    }
    fn confirmation_controls(&self, (cmd, args): (&'static str, Value), cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        h_flex()
            .justify_end()
            .gap_2()
            .child(
                self.button("cancel-confirm", "取消", cx)
                    .on_click(cx.listener(|s, _, w, cx| s.dismiss_confirmation(w, cx))),
            )
            .child(
                self.button("accept-confirm", "确认", cx)
                    .bg(c.primary)
                    .text_color(white())
                    .disabled(
                        self.busy
                            || cmd == "automation_retry_runs"
                                && args["runIds"].as_array().is_none_or(Vec::is_empty),
                    )
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.dismiss_confirmation(w, cx);
                        s.perform(cmd, args.clone(), cx);
                    })),
            )
    }
    pub(super) fn task_overlay(&self, card: Div, cx: &Context<Self>) -> Div {
        div()
            .absolute()
            .inset_0()
            .track_focus(&self.confirm_focus)
            .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    s.dismiss_confirmation(w, cx);
                }
            }))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(black().opacity(0.32))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, w, cx| s.dismiss_confirmation(w, cx)),
                    ),
            )
            .child(card.occlude())
    }

    fn retry_selections(&self, args: &Value, cx: &Context<Self>) -> Div {
        use gpui_kit::component::{checkbox::Checkbox, Disableable};
        let mut rows = v_flex().gap_2();
        for &id in &self.retry_choices {
            let checked = args["runIds"]
                .as_array()
                .is_some_and(|ids| ids.iter().any(|v| v.as_i64() == Some(i64::from(id))));
            rows = rows.child(
                Checkbox::new(("retry-run-choice", id as usize))
                    .label(format!("运行记录 #{id}"))
                    .checked(checked)
                    .disabled(self.busy)
                    .on_change(cx.listener(move |s, checked, _, cx| {
                        if let Some((_, args, _)) = &mut s.confirmation {
                            if let Some(ids) = args["runIds"].as_array_mut() {
                                ids.retain(|v| v.as_i64() != Some(i64::from(id)));
                                if *checked {
                                    ids.push(json!(id));
                                }
                            }
                        }
                        cx.notify();
                    })),
            );
        }
        rows
    }
}
