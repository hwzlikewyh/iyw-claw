use super::*;
use crate::appearance::Colors;
impl Message {
    pub(super) fn topic_row(
        &self,
        (outcome, last, avatar, owner): (Option<Div>, bool, Option<usize>, WeakEntity<Workspace>),
        w: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        use gpui_kit::component::text::{TextView, TextViewState};
        let c = Colors::get(cx);
        let user = self.sender_kind == "user";
        let time = crate::relative_time::MessageTime::parse(&self.created_at, true)
            .map(|t| t.local_clock)
            .unwrap_or_default();
        let name = self.bot_name.clone().unwrap_or_else(|| {
            if user {
                "你"
            } else if self.bot_id.is_some() {
                "Bot"
            } else {
                "系统"
            }
            .into()
        });
        let header = h_flex()
            .gap_2()
            .text_xs()
            .line_height(rems(1.))
            .text_color(c.muted_fg)
            .when(user, |r| r.justify_end());
        let header = if let Some(id) = self.bot_id {
            let target = owner.clone();
            header.child(avatar::badge(avatar, true, cx)).child(
                gpui_kit::base::Button::new(("message-author", self.id as usize))
                    .accessibility_label(format!("编辑 Bot {name}"))
                    .text_color(c.foreground)
                    .font_weight(FontWeight::MEDIUM)
                    .hover(|s| s.underline())
                    .child(name)
                    .on_click(move |_, w, cx| {
                        let _ = target.update(cx, |s, cx| {
                            if s.bots.profiles.iter().any(|b| b.id == id) {
                                s.bot_dialog(dialog::Mode::Profile(Some(id)), w, cx);
                            }
                        });
                    }),
            )
        } else {
            header.child(name)
        };
        let body = div()
            .min_w_0()
            .text_sm()
            .line_height(rems(1.25))
            .when(user, |v| v.max_w(relative(0.88)).rounded(px(10.)).bg(c.muted).px_4().py_3())
            .when(!user, |v| v.w_full());
        let body = if user && !self.content.contains(['*', '_', '[', '`', '~', '#', '>']) {
            body.child(self.content.clone())
        } else {
            let key = SharedString::from(format!("bot-reply-{}-{}", self.topic_id, self.id));
            let state = w.use_keyed_state(key, cx, |_, cx| TextViewState::markdown(&self.content, cx));
            let view = crate::message_links::attach(TextView::new(&state).selectable(true), owner);
            body.child(view.style(crate::live_markdown::response_style().paragraph_gap(rems(1.))))
        };
        v_flex()
            .id(("bot-message", self.id as usize))
            .role(Role::Article)
            .group("bot-message-row")
            .w_full()
            .min_w_0()
            .pt_5()
            .gap(rems(0.875))
            .when(user, |r| r.items_end())
            .child(header.child(time))
            .child(body)
            .children(outcome)
            .when(last, |v| v.pb_5())
            .into_any_element()
    }
    pub(super) fn outcome(&self, room: &Thread, cx: &App) -> Option<Div> {
        let r = room.runs.iter().rev().find(|r| {
            r["rootMessageId"] == self.id && matches!(r["state"].as_str(), Some("failed" | "stopped"))
        })?;
        let failed = r["state"] == "failed";
        let c = Colors::get(cx);
        let label = if failed { "本轮运行失败" } else { "本轮已停止" };
        Some(div().text_xs().text_color(if failed { c.danger() } else { c.muted_fg }).child(label))
    }
    fn millis(&self) -> i64 {
        crate::turn_completion::millis(&Value::String(self.created_at.clone())).unwrap_or(i64::MAX)
    }
    pub(super) fn row(&self, (bots,owner):(&Bots,WeakEntity<Workspace>), cx: &App) -> AnyElement {
        let user = self.sender_kind == "user";
        let label = match self.sender_kind.as_str() {
            "user" => "你",
            "system" => "系统",
            _ => self.bot_name.as_deref().unwrap_or("Bot"),
        };
        let time = crate::relative_time::MessageTime::parse(&self.created_at, true)
            .map(|t| t.local_clock)
            .unwrap_or_default();
        let c = Colors::get(cx);
        v_flex()
            .id(("bot-message", self.id as usize))
            .role(Role::Article)
            .group("bot-message-row")
            .w_full()
            .min_w_0()
            .gap_1()
            .py_2()
            .when(user, |r| r.items_end())
            .child(div().text_xs().text_color(c.muted_fg).child(format!("{label}   {time}")))
            .child(
                div()
                    .max_w(relative(if user { 0.85 } else { 1. }))
                    .min_w_0()
                    .text_sm()
                    .when(user, |b| b.bg(c.muted).rounded_xl().px_3().py_2())
                    .child(self.content.clone()),
            )
            .child(self.actions(bots,owner))
            .children(self.outcome(&bots.chat,cx))
            .into_any_element()
    }
}
impl Workspace {
    pub(crate) fn has_bot_history(&self) -> bool {
        !self.bots.chat.messages.is_empty()
    }
    pub(crate) fn before_turn(&self, index: usize, child: AnyElement, cx: &Context<Self>) -> AnyElement {
        let messages = &self.bots.chat.messages;
        if messages.is_empty() || self.conversation_share.is_some() {
            return child;
        }
        let boundary = |ix: usize| {
            if ix == 0 {
                return 0;
            }
            if ix > self.history.len() {
                return messages.len();
            }
            let time = self.history.row(ix - 1).1.bot_boundary();
            messages.partition_point(|m| m.millis() <= time)
        };
        let from = boundary(index - 1);
        let to = boundary(index);
        if from >= to {
            return child;
        }
        v_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .children(messages[from..to].iter().map(|m| m.row((&self.bots,cx.weak_entity()),cx)))
            .child(child)
            .into_any_element()
    }
    pub(super) fn bot_activity(&self, thread: &Thread, cx: &Context<Self>) -> Div {
        let mut view = v_flex().min_w_0().text_xs().gap_1();
        let error = self.bots.error.as_ref().or(thread.error.as_ref()).or(self.bots.catalog_error.as_ref());
        if let Some(error) = error {
            view = view.child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().text_color(Colors::get(cx).danger()).child(error.clone()))
                    .child(Button::new("bot-retry").small().ghost().label("刷新").on_click(cx.listener(
                        |s, _, _, cx| {
                            s.bots.error = None;
                            s.refresh_bots(cx);
                            cx.notify();
                        },
                    ))),
            );
        }
        if let Some(run) = thread
            .runs
            .iter()
            .find(|r| active(r))
            .or_else(|| thread.runs.last().filter(|_| self.displayed_topic().is_none()))
        {
            if active(run) {
                view = view.child(self.bot_running(run, thread, cx));
            } else if run["state"] == "failed" {
                view = view.child(run["failure"].as_str().unwrap_or("本轮运行失败").to_owned());
            } else if run["state"] == "stopped" {
                view = view.child("本轮已停止");
            }
        }
        view
    }
    fn bot_running(&self, run: &Value, thread: &Thread, cx: &Context<Self>) -> Div {
        let id = run["id"].as_i64().unwrap_or_default();
        let topic = thread.topic.unwrap_or_default();
        let mut steps = v_flex().min_w_0().flex_1();
        let rows = run["steps"].as_array().map(Vec::as_slice).unwrap_or_default();
        if let (Some(total), Some(size)) = (run["rounds"].as_u64(), run["membersPerRound"].as_u64().filter(|v| *v > 0)) {
            let current = (rows.len() as u64).div_ceil(size).min(total);
            steps = steps.child(format!("第 {current} / {total} 轮"));
        }
        for step in rows.iter().filter(|step| !matches!(step["status"].as_str(), Some("completed" | "stopped"))) {
            let status = match step["status"].as_str() {
                Some("queued") => "排队中",
                Some("starting") => "正在启动",
                Some("waiting") => "等待确认",
                Some("completed") => "已完成",
                Some("failed") => "失败",
                Some("stopped") => "已停止",
                _ => "正在回复",
            };
            let name = step["bot"]["name"].as_str().unwrap_or("Bot");
            let error = step["error"].as_str().unwrap_or("");
            steps = steps.child(format!("{name} · {status} {error}"));
        }
        h_flex().w_full().gap_2().child(steps).child(
            Button::new("stop-group")
                .small()
                .ghost()
                .label("停止")
                .disabled(thread.stopping.contains(&id))
                .on_click(cx.listener(move |s, _, _, cx| s.stop_bots((topic, id), cx))),
        )
    }
    pub(super) fn stop_bots(&mut self, (topic, id): (i32, i64), cx: &mut Context<Self>) {
        let Some(thread) = self.bots.thread(topic) else {
            return;
        };
        if !thread.runs.iter().any(|r| r["id"] == id && active(r)) || !thread.stopping.insert(id) {
            return;
        }
        self.run(
            cx,
            move |api| api.call::<Value>("bot_group_stop_run", json!({"runId":id})),
            move |s, result, cx| {
                let Some(thread) = s.bots.thread(topic) else {
                    return;
                };
                thread.stopping.remove(&id);
                if let Err(message) = result {
                    s.bots.error = Some(message)
                }
                s.read_thread(topic, cx);
            },
        );
        cx.notify();
    }
}
