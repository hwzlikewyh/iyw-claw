use super::*;

impl ComposerField {
    pub(in crate::composer_field) fn skill_key(
        &mut self,
        key: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.suggestions.query.is_none()
            || self
                .input
                .update(cx, |i, cx| i.marked_text_range(w, cx).is_some())
        {
            cx.propagate();
            return;
        }
        let menu = &mut self.suggestions;
        if Query::read(self.input.read(cx)) != menu.query {
            menu.dismiss();
            cx.notify();
            cx.propagate();
            return;
        }
        let trigger = menu.query.as_ref().map(|q| q.trigger);
        match key {
            "escape" => menu.dismiss(),
            "tab" | "shift-tab" if trigger == Some('@') => menu.cycle_group(key == "tab"),
            "up" | "down" if !menu.rows.is_empty() => {
                let count = menu.rows.len();
                menu.selected = (menu.selected + if key == "up" { count - 1 } else { 1 }) % count;
                menu.scroll
                    .scroll_to_item(menu.selected, ScrollStrategy::Nearest);
            }
            "enter" | "tab" if !menu.rows.is_empty() => {
                let index = menu.selected;
                self.choose_skill(index, w, cx);
            }
            "up" | "down" | "enter" if trigger == Some('@') => {}
            "enter" if menu.loading && matches!(trigger, Some('#' | '$')) => {}
            _ => {
                cx.propagate();
                return;
            }
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}
