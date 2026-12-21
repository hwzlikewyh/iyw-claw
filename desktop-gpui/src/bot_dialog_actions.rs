use crate::choice_menu::ChoiceMenu;
use super::*;

const WINDOW: usize = 40;
const PREVIEW: usize = 150;
const MAX_MESSAGE: usize = 20_000;
impl Form {
    pub(super) fn memory(&self, work: &Workspace, topic: i32, cx: &Context<Self>) -> Div {
        let mut options = vec![(None, "全部发言".to_owned()), (Some(0), "用户".into())];
        if let Some(group) = work.bots.group(topic) {
            options.extend(group.members.iter().map(|m| (Some(m.bot.id), m.bot.name.clone())));
        }
        let label = options
            .iter()
            .find(|(id, _)| *id == self.author)
            .map(|(_, n)| n.clone())
            .unwrap_or("按发言人筛选".into());
        let owner = cx.weak_entity();
        let selected = self.author;
        let picker = Button::new("memory-author")
            .outline()
            .label(label)
            .accessibility_label("按发言人筛选")
            .dropdown_caret(true)
            .choices("按发言人筛选", move |menu| {
                for (id, name) in &options {
                    let owner = owner.clone();
                    let author = *id;
                    menu.option(name.clone(), author == selected, move |_, cx| {
                        let _ = owner.update(cx, |f, cx| {
                            f.author = author;
                            cx.notify()
                        });
                    });
                }
            });
        let mut body = v_flex()
            .gap_2()
            .text_xs()
            .child(
                "仅查看当前话题最近 40 条消息。每轮最多选用 8 条，点击可定位原文。群消息不会写入个人偏好。",
            )
            .child(picker);
        let muted = cx.theme().muted;
        let mut found = false;
        for m in work.bots.messages(topic).iter().rev().take(WINDOW) {
            if self
                .author
                .is_some_and(|id| if id == 0 { m.sender_kind != "user" } else { m.bot_id != Some(id) })
            {
                continue;
            }
            found = true;
            let id = m.id;
            let time = crate::relative_time::MessageTime::parse(&m.created_at, true)
                .map(|t| t.local_clock)
                .unwrap_or_default();
            let preview = m.content.chars().take(PREVIEW).collect::<String>();
            body = body.child(
                gpui_kit::base::Button::new(("topic-memory", id as usize))
                    .accessibility_label("定位原文")
                    .flex()
                    .flex_col()
                    .items_start()
                    .w_full()
                    .p_2()
                    .rounded_md()
                    .hover(move |v| v.bg(muted))
                    .child(format!("{} · {time}", m.author()))
                    .child(div().w_full().text_sm().truncate().child(preview))
                    .on_click(cx.listener(move |f, _, w, cx| {
                        f.close(w, cx);
                        let _ = f.owner.update(cx, |s, cx| s.jump_bot(topic, id, cx));
                    })),
            );
        }
        body.when(!found, |v| v.child("暂无匹配的消息"))
    }

    pub(super) fn resend(&mut self, (topic, root): (i32, i32), w: &mut Window, cx: &mut Context<Self>) {
        let text = self.persona.read(cx).value().trim().to_owned();
        if text.is_empty() || text.chars().count() > MAX_MESSAGE {
            self.error = Some(format!("请输入 1 至 {MAX_MESSAGE} 个字符。"));
            cx.notify();
            return;
        }
        let Some(owner) = self.owner.upgrade() else { return };
        let form = cx.weak_entity();
        self.error = None;
        self.saving = true;
        owner.update(cx, |s, cx| s.replay_bot((topic, root, text), Some(form), w, cx));
        cx.notify();
    }
}
