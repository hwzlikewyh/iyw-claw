use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Pin(bool),
    Status(&'static str),
    Delete,
}

impl Action {
    fn apply(self, api: &Service, id: i32) -> Result<(), String> {
        let (cmd, args) = match self {
            Self::Pin(value) => (
                "update_conversation_pinned",
                json!({"conversationId":id,"pinned":value}),
            ),
            Self::Status(status) => (
                "update_conversation_status",
                json!({"conversationId":id,"status":status}),
            ),
            Self::Delete => ("delete_conversation", json!({"conversationId":id})),
        };
        api.call::<Value>(cmd, args).map(|_| ())
    }
}

impl Manager {
    pub(super) fn targets(&self) -> Vec<i32> {
        self.rows
            .iter()
            .map(|r| r.chat.id)
            .filter(|id| self.selected.contains(id))
            .collect()
    }
    pub(super) fn run(
        &mut self,
        action: Action,
        ids: Vec<i32>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending || self.query.is_some() || ids.is_empty() {
            return;
        }
        self.pending = true;
        self.notice = None;
        self.error = None;
        let api = self.api.clone();
        // 每项完成后回到 UI 线程，窗口已释放时停止后续操作。
        cx.spawn_in(w, async move |view, cx| {
            let mut failures = HashSet::new();
            let mut error = None;
            let mut completed = 0;
            for id in ids {
                if view.upgrade().is_none() {
                    return;
                }
                let client = api.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { action.apply(&client, id) })
                    .await;
                match result {
                    Ok(()) => {
                        completed += 1;
                        let _ = view.update_in(cx, |s, w, cx| s.applied(action, id, w, cx));
                    }
                    Err(e) => {
                        failures.insert(id);
                        error.get_or_insert(e);
                    }
                }
            }
            let _ = view.update(cx, |s, cx| {
                s.pending = false;
                s.notice = Some(match error {
                    Some(e) => format!("已完成 {completed} 项，{} 项失败：{e}", failures.len()),
                    None => format!("已处理 {completed} 个会话"),
                });
                eprintln!(
                    "会话管理器批处理完成，成功 {completed} 项，失败 {} 项",
                    failures.len()
                );
                s.selected = failures;
                let _ = s.owner.update(cx, |o, cx| o.refresh_sidebar(cx));
                s.load(false, cx);
            });
        })
        .detach();
        cx.notify();
    }
    fn applied(&mut self, action: Action, id: i32, w: &mut Window, cx: &mut Context<Self>) {
        if action == Action::Delete {
            self.rows.retain(|r| r.chat.id != id);
            let _ = self.owner.update(cx, |o, cx| {
                o.remove_managed_conversation(id, w, cx);
            });
        }
        cx.notify();
    }

    pub(super) fn confirm_delete(&self, w: &mut Window, cx: &mut Context<Self>) {
        let ids = self.targets();
        if ids.is_empty() || self.pending {
            return;
        }
        let manager = cx.weak_entity();
        let content = Rc::new(move |_: &mut Window, cx: &mut App| {
            let ids = ids.clone();
            let cancel = manager.clone();
            let confirm = manager.clone();
            let title = format!("删除 {} 个会话？", ids.len());
            let m = Metrics::new(1., cx);
            let colors = Colors::get(cx);
            let footer = h_flex()
                .justify_end()
                .gap_2()
                .child(m.button("manager-cancel-delete", "取消", false).on_click(
                    move |_, w, cx| {
                        if let Some(s) = cancel.upgrade() {
                            s.update(cx, |s, cx| s.close_confirmation(w, cx));
                        }
                    },
                ))
                .child(
                    m.button("manager-confirm-delete", "确认", true)
                        .bg(colors.danger()).text_color(white()).hover(move|v|v.bg(colors.danger().opacity(0.85)))
                        .on_click(move |_, w, cx| {
                            let _ = confirm.update(cx, |s, cx| {
                                s.close_confirmation(w, cx);
                                s.run(Action::Delete, ids.clone(), w, cx);
                            });
                        }),
                );
            v_flex()
                .p_6()
                .gap_4()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::MEDIUM)
                        .child(text(title)),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(colors.muted_fg)
                        .child(text("此操作不可撤销。")),
                )
                .child(footer)
                .into_any_element()
        });
        let _ = self.owner.update(cx, |o, cx| {
            o.open_native_dialog(
                (
                    DialogLayout::Standard,
                    "确认删除会话",
                    content,
                    Rc::new(|_| true),
                ),
                w,
                cx,
            )
        });
    }
    fn close_confirmation(&self, w: &mut Window, cx: &mut App) {
        let modal = self
            .owner
            .upgrade()
            .and_then(|o| o.read(cx).native_dialogs.last().map(|m| m.downgrade()));
        if let Some(m) = modal {
            NativeDialog::dismiss(&m, w, cx);
        }
    }
}
