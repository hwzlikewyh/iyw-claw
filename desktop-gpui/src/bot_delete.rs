use super::*;

struct Target {
    data: Value,
    name: String,
    warning: &'static str,
    topics: Vec<i32>,
}
impl Bots {
    fn delete_target(&self, (kind, id): (&str, i32)) -> Option<Target> {
        let mut data = json!({"id":id,"kind":kind});
        let (name, warning, topics) = match kind {
            "profile" => {
                let bot = self.profiles.iter().find(|b| b.id == id)?;
                (
                    bot.name.clone(),
                    "此 Bot 会从所有对话中移除。旧消息及其署名会保留，绑定的定时任务会暂停。",
                    vec![],
                )
            }
            "group" => {
                let g = self.groups.iter().find(|g| g.id == id)?;
                (
                    g.name.clone(),
                    "将删除此群聊的所有话题和消息，并暂停绑定的定时任务。磁盘上的工作区文件会保留。",
                    g.topics.iter().map(|t| t.id).collect(),
                )
            }
            "topic" => {
                let g = self.groups.iter().find(|g| g.topics.iter().any(|t| t.id == id))?;
                data["groupId"] = g.id.into();
                let t = g.topics.iter().find(|t| t.id == id)?;
                (
                    t.title.clone(),
                    "将删除此话题的消息和群聊运行记录，并暂停绑定的定时任务。磁盘上的工作区文件会保留。",
                    vec![id],
                )
            }
            _ => return None,
        };
        Some(Target {
            data,
            name,
            warning,
            topics,
        })
    }
}
use crate::{appearance::Colors, dialog_controls::Metrics, motion::DialogLayout, native_dialog::NativeDialog};
use std::rc::Rc;

struct Confirmation {
    target: Target,
    owner: WeakEntity<Workspace>,
    parent: Option<WeakEntity<NativeDialog>>,
    modal: Option<WeakEntity<NativeDialog>>,
    epoch: u64,
    busy: bool,
    error: Option<String>,
}

impl Workspace {
    pub(super) fn confirm_delete_bot(&mut self, key: (&str, i32), w: &mut Window, cx: &mut Context<Self>) {
        self.open_deletion((key, None), w, cx);
    }

    pub(super) fn confirm_profile_delete(
        &mut self,
        id: i32,
        (parent, w): (Option<WeakEntity<NativeDialog>>, &mut Window),
        cx: &mut Context<Self>,
    ) {
        self.open_deletion((("profile", id), parent), w, cx);
    }

    fn open_deletion(
        &mut self,
        (key, parent): ((&str, i32), Option<WeakEntity<NativeDialog>>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.bots.delete_target(key) else {
            return;
        };
        if self.bots.saving {
            return;
        }
        let owner = cx.weak_entity();
        let form = cx.new(|_| Confirmation {
            target,
            owner,
            parent,
            modal: None,
            epoch: self.controls.epoch,
            busy: false,
            error: None,
        });
        let body = form.clone();
        let guard = form.downgrade();
        let modal = self.open_native_dialog(
            (
                DialogLayout::Standard,
                "确认删除",
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(move |cx| guard.upgrade().is_none_or(|f| !f.read(cx).busy)),
            ),
            w,
            cx,
        );
        modal.update(cx, |s, _| s.backdrop_closable = false);
        form.update(cx, |s, _| s.modal = Some(modal.downgrade()));
    }

    fn forget_topics(&mut self, ids: &[i32]) {
        if self.displayed_topic().is_some_and(|t| ids.contains(&t)) {
            self.page_view = Some(("Bot 群聊".into(), Page::Bot(None)));
        }
        if self.bots.last_topic.is_some_and(|t| ids.contains(&t)) {
            self.bots.last_topic = None;
        }
        for id in ids {
            self.bots.inputs.remove(id);
            self.bots.outgoing.remove(id);
        }
        self.bots.preferences.retain(|(topic, _, _), _| !ids.contains(topic));
    }
}

impl Confirmation {
    fn close(&self, w: &mut Window, cx: &mut App) {
        if let Some(modal) = &self.modal {
            NativeDialog::dismiss(modal, w, cx);
        }
    }

    fn confirm(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(owner) = self.owner.upgrade() else { return };
        let workspace = owner.read(cx);
        if workspace.controls.epoch != self.epoch || workspace.bots.saving {
            self.error = Some("当前状态已变化，请重新打开。".into());
            cx.notify();
            return;
        }
        let Some(api) = workspace.api.clone() else { return };
        let args = json!({"input":{"target":self.target.data,"expectedName":self.target.name}});
        let epoch = self.epoch;
        self.busy = true;
        self.error = None;
        owner.update(cx, |s, cx| {
            s.bots.saving = true;
            s.bots.error = None;
            cx.notify();
        });
        let owner = owner.downgrade();
        let topics = self.target.topics.clone();
        let task = api.read_async::<u64>(cx.background_executor(), "delete_bot_group_item", args);
        cx.spawn_in(w, async move |view, cx| {
            let result = task.await;
            let _ = owner.update(cx, |s, cx| {
                if s.controls.epoch != epoch {
                    return;
                }
                s.bots.saving = false;
                if let Ok(paused) = &result {
                    s.forget_topics(&topics);
                    if *paused > 0 {
                        s.bots.error = Some(format!("已暂停 {paused} 个关联任务"));
                    }
                }
                s.refresh_bots(cx);
                cx.notify();
            });
            let _ = view.update_in(cx, |form, w, cx| form.finish(result, w, cx));
        })
        .detach();
        cx.notify();
    }

    fn finish(&mut self, result: Result<u64, String>, w: &mut Window, cx: &mut Context<Self>) {
        self.busy = false;
        if let Err(message) = result {
            let reason = if message.contains("BOT_DELETE_BUSY") {
                "请先停止相关群聊运行或定时任务，再删除。"
            } else if message.contains("BOT_DELETE_RENAMED") {
                "名称已更改，请刷新后重新选择。"
            } else {
                "删除失败，请检查后台版本并刷新后重试。"
            };
            eprintln!("删除 Bot 项目失败，类型={}，原因={reason}", self.target.data["kind"]);
            self.error = Some(reason.into());
            cx.notify();
            return;
        }
        self.close(w, cx);
        if let Some(parent) = &self.parent {
            NativeDialog::dismiss(parent, w, cx);
        }
    }
}

impl Render for Confirmation {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let m = Metrics::new(1., cx);
        let danger = c.danger();
        let cancel = m
            .button("cancel-delete-bot", "取消", false)
            .disabled(self.busy)
            .on_click(cx.listener(|s, _, w, cx| s.close(w, cx)));
        let label = if self.busy { "正在删除…" } else { "确认删除" };
        let delete = m
            .button("confirm-delete-bot", label, false)
            .bg(danger.opacity(0.1))
            .text_color(danger)
            .border_color(transparent_black())
            .hover(move |v| v.bg(danger.opacity(0.2)))
            .disabled(self.busy)
            .on_click(cx.listener(|s, _, w, cx| s.confirm(w, cx)));
        v_flex()
            .p_6()
            .gap_6()
            .min_w_0()
            .text_sm()
            .child(
                v_flex()
                    .gap_1p5()
                    .when(f32::from(w.viewport_size().width) < 640., |v| v.text_center())
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("删除「{}」？", self.target.name)),
                    )
                    .child(div().text_color(c.muted_fg).child(self.target.warning)),
            )
            .when_some(self.error.as_ref(), |v, error| {
                v.child(div().text_color(danger).child(error.clone()))
            })
            .child(m.footer(w).child(cancel).child(delete))
    }
}
