use super::*;

impl Menu {
    pub(super) fn keyboard_active(&self) -> bool {
        self.keyboard
    }
    pub(super) fn hover(&mut self, section: Section, w: &mut Window, cx: &mut Context<Self>) {
        if w.last_input_was_keyboard() || self.saving || self.confirmation.is_some() {
            return;
        }
        self.keyboard = false;
        self.hover_generation = self.hover_generation.wrapping_add(1);
        let pos = w.mouse_position();
        let previous = self.previous_pointer.replace(pos);
        let crossing = self.branch != Some(section)
            && previous.zip(self.child_bounds.get()).is_some_and(|(origin, b)| toward(origin, pos, b));
        if crossing {
            let generation = self.hover_generation;
            cx.spawn_in(w, async move |menu, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(300)).await;
                let _ = menu.update_in(cx, |s, w, cx| {
                    if s.hover_generation == generation {
                        s.open_branch(section, w, cx);
                    }
                });
            })
            .detach();
        } else {
            self.open_branch(section, w, cx);
        }
    }
    pub(super) fn activate_root(&mut self, section: Section, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        if section.has_children() {
            self.open_branch(section, w, cx);
        } else {
            self.operate(Action::Root(section), w, cx);
        }
    }
    pub(super) fn select_action(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        match action {
            Action::Connector(id) => self.toggle_connector(id, w, cx),
            Action::ApplyConnectors => self.reconnect(w, cx),
            other => self.operate(other, w, cx),
        }
    }
    pub(super) fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.query.update(cx, |q, cx| q.marked_text_range(w, cx).is_some()) {
            return;
        }
        let key = e.keystroke.key.as_str();
        self.keyboard = true;
        let handled = if let Some(section) = self.branch {
            self.branch_key((key, section), w, cx)
        } else {
            let sections = self.sections(cx);
            let i = sections.iter().position(|s| *s == self.selected).unwrap_or(0);
            match key {
                "up" | "down" => {
                    self.selected = sections[if key == "down" {
                        (i + 1) % sections.len()
                    } else {
                        (i + sections.len() - 1) % sections.len()
                    }];
                    true
                }
                "enter" | "right" | "space" => {
                    self.activate_root(self.selected, w, cx);
                    true
                }
                "escape" => {
                    self.dismiss(w, cx);
                    true
                }
                _ => false,
            }
        };
        if handled {
            w.prevent_default();
            cx.stop_propagation();
            cx.notify();
        }
    }
    fn branch_key(
        &mut self,
        (key, section): (&str, Section),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match key {
            "escape" | "left"
                if key == "escape" || self.cursor.is_some() || section.placeholder().is_empty() =>
            {
                self.branch = None;
                self.child_bounds.set(None);
                self.cursor = None;
                w.focus(&self.focus, cx);
                true
            }
            "up" | "down" => {
                let rows = self.visible_rows(section, cx);
                let mut enabled: Vec<_> =
                    rows.iter().enumerate().filter(|(_, r)| !r.disabled).map(|(i, _)| i).collect();
                if section == Section::Plugin {
                    enabled.push(items::PLUGIN_MARKET_INDEX);
                }
                if enabled.is_empty() {
                    return false;
                }
                let at = self.cursor.and_then(|index| enabled.iter().position(|v| *v == index));
                let n = enabled.len();
                let next = if key == "down" {
                    at.map_or(0, |i| (i + 1) % n)
                } else {
                    at.map_or(n - 1, |i| (i + n - 1) % n)
                };
                self.cursor = Some(enabled[next]);
                if enabled[next] < rows.len() {
                    self.scroll.scroll_to_item(enabled[next]);
                }
                true
            }
            "enter" if self.cursor.is_some() => {
                let rows = self.visible_rows(section, cx);
                if section == Section::Plugin && self.cursor == Some(items::PLUGIN_MARKET_INDEX) {
                    self.select_action(Action::PluginMarket, w, cx);
                } else if let Some(row) = rows.get(self.cursor.unwrap()) {
                    if !row.disabled {
                        self.select_action(row.action.clone(), w, cx);
                    }
                }
                true
            }
            _ => false,
        }
    }
}
fn toward(a: Point<Pixels>, p: Point<Pixels>, b: Bounds<Pixels>) -> bool {
    let x = if a.x < b.left() {
        b.left()
    } else if a.x > b.right() {
        b.right()
    } else {
        return false;
    };
    let t = f32::from(p.x - a.x) / f32::from(x - a.x);
    (0.0..=1.0).contains(&t)
        && t > 0.
        && p.y >= a.y + (b.top() - a.y) * t
        && p.y <= a.y + (b.bottom() - a.y) * t
}
