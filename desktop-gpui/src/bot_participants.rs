use super::*;
use crate::appearance::Colors;
use gpui_kit::{base::Button as Bare, component::tooltip::Tooltip};

impl Workspace {
    pub(crate) fn bot_trigger(&self, cx: &Context<Self>) -> Button {
        let count = self.bots.joined.as_ref().map_or(0, |g| g.members.len());
        let (icon, title) = if count == 0 {
            (IconName::UserRoundPlus, "加入 Bot".to_owned())
        } else {
            (IconName::Bot, format!("Bot · {count}"))
        };
        Button::new("invite-bot")
            .ghost()
            .small()
            .rounded_full()
            .h_7()
            .px_2()
            .gap(px(6.))
            .icon(Icon::from(icon).size_4())
            .text_color(cx.theme().muted_foreground)
            .child(div().text_xs().child(title))
            .accessibility_label("加入 Bot")
            .tooltip("加入 Bot")
            .disabled(self.bots.saving || self.pending || self.busy)
            .on_click(cx.listener(|s, _, w, cx| s.invite_bots(w, cx)))
    }
    pub(crate) fn update_bot_audience(&mut self, content: &InputContent, cx: &mut Context<Self>) {
        let targets = self
            .bots
            .joined
            .as_ref()
            .filter(|_| content.text().contains('@'))
            .and_then(|g| mentions::recipients(&send::plain(content), &g.profiles()).ok())
            .unwrap_or_default();
        if targets == self.bots.addressed {
            return;
        }
        self.bots.addressed = targets;
        if let Some(bot) = self.chat_recipient().map(|(_, bot)| bot) {
            self.load_agent_models((bot.agent_type.clone(), false), cx);
        }
        cx.notify();
    }
    pub(crate) fn chat_recipient(&self) -> Option<(i32, &Profile)> {
        let thread = &self.bots.chat;
        let bot = self
            .bots
            .joined
            .as_ref()?
            .members
            .iter()
            .map(|m| &m.bot)
            .filter(|b| b.enabled && self.bots.addressed.contains(&b.id))
            .min_by_key(|b| Some(b.id) != thread.editing)?;
        Some((thread.topic?, bot))
    }
    pub(crate) fn conversation_bots(&self, cx: &Context<Self>) -> Div {
        let mut view = v_flex().min_w_0().w_full().child(self.bot_activity(&self.bots.chat, cx));
        let Some(group) = self.bots.joined.as_ref().filter(|g| !g.members.is_empty()) else { return view };
        let c = Colors::get(cx);
        let selected = self.chat_recipient().map(|(_, b)| b.id);
        let label = if selected.is_some() { "回复人" } else { "点名回复" };
        let mut strip = h_flex()
            .id("bot-participants")
            .w_full()
            .min_w_0()
            .gap_1()
            .px_1()
            .py(px(6.))
            .overflow_x_scroll()
            .text_xs()
            .text_color(c.muted_fg)
            .child(div().flex_shrink_0().child(label));
        for m in &group.members {
            strip = strip.child(self.participant_button(&m.bot, selected, cx));
        }
        if self.bots.saving {
            view = view.child(div().text_xs().text_color(c.muted_fg).child("正在加入 Bot…"));
        }
        view.child(
            strip.child(
                Bare::new("invite-chat-member")
                    .size_7()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .hover(move |v| v.bg(c.muted))
                    .accessibility_label("管理对话中的 Bot")
                    .tooltip(|w, cx| Tooltip::new("加入 Bot").build(w, cx))
                    .child(Icon::from(IconName::Plus).size(px(14.)))
                    .on_click(cx.listener(|s, _, w, cx| s.invite_bots(w, cx))),
            ),
        )
    }
    fn participant_button(&self, bot: &Profile, selected: Option<i32>, cx: &Context<Self>) -> Bare {
        let bot = bot.clone();
        let c = Colors::get(cx);
        let id = bot.id;
        let addressed = self.bots.addressed.contains(&id);
        let hint = format!("{} · {}", bot.name, self.bot_agent(&bot));
        Bare::new(("mention-member", id as usize))
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_1()
            .h_7()
            .rounded_md()
            .px_2()
            .text_xs()
            .selected(addressed)
            .accessibility_label(format!("提及 {}", bot.name))
            .disabled(!bot.enabled || self.bots.saving)
            .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
            .hover(move |v| v.bg(c.muted))
            .when(addressed, |b| b.bg(c.muted).text_color(c.foreground))
            .when(selected == Some(id), |b| b.bg(c.primary.opacity(0.1)).text_color(c.primary))
            .child(avatar::badge(bot.avatar, false, cx))
            .child(div().max_w(rems(8.)).truncate().child(format!("@{}", bot.name)))
            .on_click(cx.listener(move |s, _, w, cx| {
                s.bots.chat.editing = Some(id);
                if !s.bots.addressed.contains(&id) {
                    s.draft.update(cx, |f, cx| {
                        let text = f.content();
                        let end = text.text().len();
                        f.set_selected_range(end..end, cx);
                        if text.text().chars().next_back().is_some_and(|c| !c.is_whitespace()) {
                            f.replace(" ", w, cx);
                        }
                    });
                    s.mention_bot(Some(bot.clone()), w, cx);
                } else {
                    s.load_agent_models((bot.agent_type.clone(), false), cx);
                }
                cx.notify();
            }))
    }
}

impl Bots {
    pub(crate) fn candidates(&self) -> Vec<Profile> {
        let mut members = self.joined.as_ref().map(Group::profiles).unwrap_or_default();
        members.retain(|b| b.enabled);
        let mut other = self
            .profiles
            .iter()
            .filter(|b| b.enabled && !members.iter().any(|m| m.id == b.id))
            .cloned()
            .collect();
        members.append(&mut other);
        members
    }
    pub(crate) fn joined(&self, id: i32) -> bool {
        self.joined.as_ref().is_some_and(|g| g.contains(id))
    }
    pub(crate) fn participating(&self) -> bool {
        self.joined.as_ref().is_some_and(|g| g.members.iter().any(|m| m.bot.enabled))
    }
    pub(crate) fn remember(&mut self, id: Option<i32>, text: &str) {
        let Some(old) = self.recipients.get_mut(&id) else {
            return;
        };
        if let Ok(ids) = mentions::recipients(text, old) {
            old.retain(|b| ids.contains(&b.id));
        }
    }
}
