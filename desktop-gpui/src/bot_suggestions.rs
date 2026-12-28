use super::*;
use crate::composer_field::{group_mention, reference_popup, reference_surface};
use crate::workspace_settings::shortcuts::Dispatch;
use gpui_kit::base::Button as OptionButton;
use std::ops::Range;
struct Matches {
    range: Range<usize>,
    names: Vec<String>,
    selected: usize,
}
impl Workspace {
    fn mention_matches(&self, cx: &App) -> Option<Matches> {
        let selected = self.bots.suggest?;
        let topic = self.displayed_topic()?;
        let field = self.bots.inputs.get(&topic)?.read(cx);
        let (range, query) = group_mention(field)?;
        let group = self.bots.group(topic)?;
        let mut names: Vec<_> = group
            .members
            .iter()
            .map(|member| &member.bot)
            .filter(|bot| bot.enabled && self.matches_member(bot, &query))
            .map(|bot| bot.name.clone())
            .collect();
        if "everyone 所有人 全体成员".contains(&query) {
            names.push("所有人".to_owned());
        }
        let selected = selected.min(names.len().saturating_sub(1));
        Some(Matches { range, selected, names })
    }

    fn matches_member(&self, bot: &Profile, query: &str) -> bool {
        query.is_empty() || bot.name.to_lowercase().contains(query)
            || "bot".contains(query) || self.bot_agent(bot).to_lowercase().contains(query)
            || bot.description.to_lowercase().contains(query)
    }
    pub(super) fn choose_suggestion(
        &mut self,
        choice: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(m) = self.mention_matches(cx) else {
            return false;
        };
        let Some(input) = self.displayed_topic().and_then(|id| self.bot_input(id)) else {
            return false;
        };
        // 空列表也接收确认键，防止尚未匹配的 @ 文本直接发到群聊。
        let Some(name) = choice.as_ref().or_else(|| m.names.get(m.selected)) else { return true };
        if !m.names.contains(name) {
            return false;
        }
        self.bots.suggest = None;
        input.update(cx, |field, cx| {
            field.focus(w, cx);
            field.set_selected_range(m.range, cx);
            field.replace_text_in_range(None, &format!("@{name} "), w, cx);
        });
        cx.notify();
        true
    }
    pub(super) fn group_key(&mut self, action: &Dispatch, w: &mut Window, cx: &mut Context<Self>) {
        let Some(topic) = self.displayed_topic() else { return };
        let Some(input) = self.bots.inputs.get(&topic) else { return };
        if input.read(cx).is_composing() || !input.read(cx).is_editable() || self.dialog_count > 0 {
            return;
        }
        match action.id.as_str() {
            "send_message" => self.submit_bot((topic, vec![]), w, cx),
            "newline_in_message" => crate::composer_field::newline(input, w, cx),
            _ => cx.propagate(),
        }
    }

    pub(super) fn suggestion_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.mention_matches(cx) else {
            cx.propagate();
            return;
        };
        let Some(input) = self.displayed_topic().and_then(|id| self.bot_input(id)) else {
            cx.propagate();
            return;
        };
        let field = input.read(cx);
        if !field.focus_handle(cx).is_focused(w) || field.is_composing() || !field.is_editable() {
            cx.propagate();
            return;
        }
        let count = m.names.len();
        match key {
            "up" | "down" | "enter" | "tab" if count == 0 => {}
            "up" => self.bots.suggest = Some((m.selected + count - 1) % count),
            "down" => self.bots.suggest = Some((m.selected + 1) % count),
            "escape" => self.bots.suggest = None,
            "tab" | "enter" => {
                self.choose_suggestion(None, w, cx);
            }
            _ => return cx.propagate(),
        }
        let scroll = &self.bots.suggestion_scroll;
        match self.bots.suggest.filter(|index| *index < count) {
            Some(0) => scroll.set_offset(Point::default()),
            Some(index) if index + 1 == count => scroll.scroll_to_bottom(),
            Some(index) => scroll.scroll_to_item(index),
            None => {}
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
    pub(super) fn bot_suggestions(&self, w: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let topic = self.displayed_topic()?;
        let input = self.bots.inputs.get(&topic)?;
        if !input.read(cx).focus_handle(cx).is_focused(w) || self.dialog_count > 0 {
            return None;
        }
        let m = self.mention_matches(cx)?;
        let group = self.bots.group(topic)?;
        let header = h_flex()
            .flex_shrink_0()
            .border_b_1()
            .border_color(cx.theme().border)
            .p_1()
            .child(h_flex().gap_1().px_2().py_1().rounded_md().bg(cx.theme().accent)
                .text_xs().font_weight(FontWeight::MEDIUM).child("成员")
                .child(div().rounded_sm().bg(cx.theme().muted).px_1().child(m.names.len().to_string())));
        let mut list = v_flex()
            .id("topic-suggestions")
            .role(Role::ListBox)
            .aria_label("群聊成员")
            .w_full()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.bots.suggestion_scroll)
            .p_1();
        if m.names.is_empty() {
            list = list.child(div().px_2().py_3().text_color(cx.theme().muted_foreground).child("无匹配项"));
        }
        for (i, name) in m.names.into_iter().enumerate() {
            let bot = group.members.iter().find(|m| m.bot.name == name).map(|m| &m.bot);
            list = list.child(self.member_option((i, i == m.selected), (name, bot), cx));
        }
        let panel = reference_surface(w, cx).child(header).child(list);
        Some(reference_popup(input.clone(), panel))
    }

    fn member_option(
        &self,
        (index, selected): (usize, bool),
        (name, bot): (String, Option<&Profile>),
        cx: &Context<Self>,
    ) -> OptionButton {
        let icon = bot
            .map(|b| avatar::badge(b.avatar, false, cx).into_any_element())
            .unwrap_or_else(|| Icon::from(IconName::UsersRound).size_5().into_any_element());
        let detail = bot.map(|b| self.bot_agent(b)).unwrap_or_else(|| "全体成员".into());
        OptionButton::new(("group-suggestion", index))
            .role(Role::ListBoxOption)
            .aria_selected(selected)
            .focusable(false)
            .accessibility_label(format!("@{name}"))
            .flex().flex_shrink_0().items_center().justify_start()
            .w_full().h_8().gap_2().px_2().rounded_md().text_left()
            .when(selected, |b| b.bg(cx.theme().accent).text_color(cx.theme().accent_foreground))
            .child(icon)
            .child(div().flex_1().min_w_0().truncate().child(name.clone()))
            .child(div().max_w(rems(10.)).truncate().text_xs().text_color(cx.theme().muted_foreground).child(detail))
            .on_hover(cx.listener(move |s, over: &bool, w, cx| {
                if *over && !w.last_input_was_keyboard() && s.bots.suggest.is_some_and(|active| active != index) {
                    s.bots.suggest = Some(index);
                    cx.notify();
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                s.choose_suggestion(Some(name.clone()), w, cx);
            }))
    }
}
