use super::*;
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
        let caret = field.selected_range();
        if !caret.is_empty() {
            return None;
        }
        let text = field.content();
        let before = text.text().get(..caret.start)?;
        let start = before.rfind('@')?;
        if before[..start].chars().next_back().is_some_and(|c| !c.is_whitespace()) {
            return None;
        }
        let keyword = &before[start + 1..];
        if keyword.contains(char::is_whitespace) {
            return None;
        }
        let query = keyword.to_lowercase();
        let g = self.bots.group(topic)?;
        let names: Vec<_> = g
            .members
            .iter()
            .filter(|m| m.bot.enabled)
            .map(|m| m.bot.name.as_str())
            .chain(["所有人"])
            .filter(|name| name.to_lowercase().contains(&query))
            .map(str::to_owned)
            .collect();
        if names.is_empty() {
            return None;
        }
        Some(Matches { range: start..caret.start, selected: selected.min(names.len() - 1), names })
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
        let name = choice.as_ref().unwrap_or(&m.names[m.selected]);
        if !m.names.contains(name) {
            return false;
        }
        self.bots.suggest = None;
        input.update(cx, |field, cx| {
            field.focus(w, cx);
            field.set_selected_range(m.range, cx);
            field.replace(&format!("@{name} "), w, cx);
        });
        cx.notify();
        true
    }
    pub(super) fn suggestion_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.mention_matches(cx) else {
            return;
        };
        let Some(input) = self.displayed_topic().and_then(|id| self.bot_input(id)) else {
            return;
        };
        if !input.read(cx).focus_handle(cx).is_focused(w)
            || input.update(cx, |field, cx| field.marked_text_range(w, cx).is_some())
        {
            return;
        }
        let count = m.names.len();
        match e.keystroke.key.as_str() {
            "up" => self.bots.suggest = Some((m.selected + count - 1) % count),
            "down" => self.bots.suggest = Some((m.selected + 1) % count),
            "escape" => self.bots.suggest = None,
            "tab" | "enter" if !e.keystroke.modifiers.shift => {
                self.choose_suggestion(None, w, cx);
            }
            _ => return,
        }
        if let Some(selected) = self.bots.suggest {
            self.bots.suggestion_scroll.scroll_to_item(selected);
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
    pub(super) fn bot_suggestions(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let m = self.mention_matches(cx)?;
        let mut list = v_flex()
            .id("topic-suggestions")
            .w_full()
            .max_h(rems(11.))
            .overflow_y_scroll()
            .track_scroll(&self.bots.suggestion_scroll)
            .border_1()
            .rounded_lg()
            .border_color(cx.theme().border)
            .p_1();
        let group = self.bots.group(self.displayed_topic()?)?;
        for (i, name) in m.names.into_iter().enumerate() {
            let bot = group.members.iter().find(|m| m.bot.name == name).map(|m| &m.bot);
            let icon = bot
                .map(|b| avatar::badge(b.avatar, false, cx).into_any_element())
                .unwrap_or_else(|| Icon::from(IconName::UsersRound).size_5().into_any_element());
            let detail = bot.map(|b| self.bot_agent(b)).unwrap_or_else(|| "全体成员".into());
            list = list.child(
                Button::new(("group-suggestion", i))
                    .ghost()
                    .small()
                    .flex_shrink_0()
                    .w_full()
                    .accessibility_label(format!("@{name}"))
                    .h_8()
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(icon)
                            .child(div().flex_1().min_w_0().truncate().child(format!("@{name}")))
                            .child(div().text_xs().text_color(cx.theme().muted_foreground).child(detail)),
                    )
                    .when(i == m.selected, |b| b.bg(cx.theme().accent))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.choose_suggestion(Some(name.clone()), w, cx);
                    })),
            );
        }
        Some(list.into_any_element())
    }
}
