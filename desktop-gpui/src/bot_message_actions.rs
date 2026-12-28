use super::*;

impl Bots {
    pub(super) fn messages(&self, topic: i32) -> &[Message] {
        [&self.room, &self.chat]
            .into_iter()
            .find(|t| t.topic == Some(topic))
            .map_or(&[], |t| t.messages.as_slice())
    }
    fn can_replay(&self, topic: i32) -> bool {
        !self.saving
            && !self.outgoing.get(&topic).is_some_and(|o| o.pending)
            && [&self.room, &self.chat].into_iter().any(|t| t.topic == Some(topic) && t.ready && !t.running())
    }
}
impl Message {
    pub(super) fn author(&self) -> &str {
        self.bot_name.as_deref().unwrap_or(match self.sender_kind.as_str() {
            "user" => "你",
            "bot" => "Bot",
            _ => "系统",
        })
    }
    pub(super) fn actions(&self, bots: &Bots, owner: WeakEntity<Workspace>) -> Div {
        let topic = self.topic_id;
        let id = self.id;
        let button = |key: &'static str, label: &'static str, icon: IconName| {
            gpui_kit::base::Button::new((key, id as usize))
                .size_6()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.)
                .group_hover("bot-message-row", |v| v.opacity(1.))
                .focus_visible(|v| v.opacity(1.))
                .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(label).build(w, cx))
                .accessibility_label(label)
                .child(Icon::from(icon).size_3())
        };
        let copied = bots.copied == Some(id);
        let target = owner.clone();
        let quote = owner.clone();
        let mut row = h_flex()
            .gap_1()
            .child(
                button(
                    "bot-copy",
                    if copied { "已复制" } else { "复制消息" },
                    if copied { IconName::Check } else { IconName::Copy },
                )
                .disabled(self.content.trim().is_empty() || copied)
                .on_click(move |_, _, cx| {
                    let _ = target.update(cx, |s, cx| s.copy_bot(topic, id, cx));
                }),
            )
            .child(button("bot-quote", "引用消息", IconName::Reply).on_click(move |_, w, cx| {
                let _ = quote.update(cx, |s, cx| s.quote_bot((topic, id), w, cx));
            }));
        let Some(root) = bots
            .messages(topic)
            .iter()
            .find(|m| m.sender_kind == "user" && m.run_id.is_some() && m.run_id == self.run_id)
            .map(|m| m.id)
        else {
            return row;
        };
        let locked = !bots.can_replay(topic);
        let edit = owner.clone();
        if root != id {
            row = row.child(button("bot-jump", "定位原消息", IconName::ArrowUp).on_click(move |_, _, cx| {
                let _ = edit.update(cx, |s, cx| s.jump_bot(topic, root, cx));
            }));
        } else {
            row = row.child(button("bot-edit", "编辑并重发", IconName::Pencil).disabled(locked).on_click(
                move |_, w, cx| {
                    let _ = edit.update(cx, |s, cx| s.bot_dialog(dialog::Mode::Replay(topic, root), w, cx));
                },
            ));
        }
        row.child(button("bot-retry-reply", "重发原消息", IconName::RotateCcw).disabled(locked).on_click(
            move |_, w, cx| {
                let _ = owner.update(cx, |s, cx| s.replay_bot((topic, root, String::new()), None, w, cx));
            },
        ))
    }
}
impl Workspace {
    fn copy_bot(&mut self, topic: i32, id: i32, cx: &mut Context<Self>) {
        let Some(m) = self.bots.messages(topic).iter().find(|m| m.id == id) else { return };
        let text = if m.sender_kind == "user" {
            crate::user_message_copy::display_text(&m.content)
        } else {
            m.content.clone()
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.bots.copied = Some(id);
        cx.notify();
        cx.spawn(async move |owner, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
            let _ = owner.update(cx, |s, cx| {
                if s.bots.copied == Some(id) {
                    s.bots.copied = None;
                    cx.notify()
                }
            });
        })
        .detach();
    }
    fn quote_bot(&mut self, (topic, id): (i32, i32), w: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.bots.messages(topic).iter().find(|m| m.id == id) else { return };
        let Some(input) = self.bot_input(topic) else { return };
        let mut quote = format!("> {}\n", m.author());
        for line in m.content.trim().lines() {
            quote.push_str(&format!("> {line}\n"));
        }
        quote.push('\n');
        input.update(cx, |f, cx| {
            f.focus(w, cx);
            f.replace(&quote, w, cx);
        });
    }
    pub(super) fn jump_bot(&mut self, topic: i32, id: i32, cx: &mut Context<Self>) {
        let rows = self.bots.messages(topic);
        let Some(index) = rows.iter().position(|m| m.id == id) else { return };
        let (layout, item_ix) = if self.displayed_topic() == Some(topic) {
            let Some(layout) = self.bots.room.layout.as_ref() else { return };
            (layout, index)
        } else {
            let when = crate::turn_completion::millis(&Value::String(rows[index].created_at.clone()))
                .unwrap_or(i64::MAX);
            let slot = (0..self.history.len())
                .find(|i| self.history.row(*i).1.bot_boundary() >= when)
                .unwrap_or(self.history.len());
            (&self.history.layout, slot + 1)
        };
        layout.scroll_to(ListOffset { item_ix, offset_in_item: px(0.) });
        cx.notify();
    }

    pub(super) fn replay_bot(
        &mut self,
        (topic, root, text): (i32, i32, String),
        form: Option<WeakEntity<dialog::Form>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let chat = self.bots.group(topic).and_then(|g| g.conversation_id);
        let allowed = self.bots.can_replay(topic)
            && self.bots.messages(topic).iter().any(|m| m.id == root && m.sender_kind == "user");
        let api = self.api.clone().filter(|_| allowed);
        let account = self.home.account.chat_account();
        let epoch = self.controls.epoch;
        if let Some(thread) = self.bots.thread(topic).filter(|_| allowed) {
            thread.replaying = true;
        }
        self.bots.error = None;
        let request = json!({"topicId":topic,"conversationId":chat,"replayFrom":root,"content":text,
            "clientMessageId":format!("bot-user-{}",uuid::Uuid::new_v4()),"preferences":[],"attachments":[]});
        cx.spawn_in(w, async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { send::start(api.ok_or("话题已切换或仍在运行")?, request, account) })
                .await;
            let error = result.err().map(|e| {
                if e.contains("0.1.438") {
                    "重发需要 0.1.438 或更新的后台，消息未发送。"
                } else if e.contains("SCHEDULED") {
                    "请前往定时任务页面重试这条消息。"
                } else {
                    "未能重发，请确认原成员还在且当前运行已停止。"
                }
            });
            let _ = owner.update_in(cx, |s, w, cx| {
                if epoch != s.controls.epoch {
                    return;
                }
                if let Some(thread) = s.bots.thread(topic).filter(|_| allowed) {
                    thread.replaying = false;
                    s.read_thread(topic, cx);
                }
                if let Some(form) = form {
                    let _ = form.update(cx, |f, cx| {
                        f.saving = false;
                        f.error = error.map(String::from);
                        if error.is_none() {
                            f.close(w, cx)
                        }
                        cx.notify();
                    });
                } else if s.bots.thread(topic).is_some() {
                    s.bots.error = error.map(String::from);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
