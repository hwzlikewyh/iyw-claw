use super::*;

impl Picker {
    fn row(&self, (index, row): (usize, Row), cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let Some(action) = row.action else {
            return div().px_2().py_1().text_xs().text_color(muted).child(row.label).into_any_element();
        };
        let (icon, label, checked) = match &action {
            Action::Group(key) => (
                if self.open.contains(key) { IconName::ChevronDown } else { IconName::ChevronRight },
                row.label.clone(),
                false,
            ),
            Action::Branch { name, remote } => {
                let short =
                    if *remote { name.split_once('/').map_or(name.as_str(), |(_, b)| b) } else { name };
                (IconName::GitBranch, name.clone(), Some(short) == self.current.as_deref())
            }
        };
        let accent = cx.theme().accent;
        Button::new(("branch-option", index))
            .role(Role::ListBoxOption)
            .selected(checked)
            .accessibility_label(label)
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .h(rems(2.))
            .items_center()
            .justify_start()
            .gap_2()
            .rounded(px(4.))
            .pl(rems(0.5 + 0.75 * row.depth as f32))
            .pr_2()
            .when(index == self.active, |r| r.bg(accent))
            .hover(move |r| r.bg(accent))
            .child(Icon::from(icon).size(rems(1.)).flex_shrink_0())
            .child(div().text_left().truncate().flex_1().text_sm().child(row.label))
            .children(checked.then(|| Icon::from(IconName::Check).size(rems(1.)).flex_shrink_0()))
            .on_hover(cx.listener(move |s, over: &bool, w, cx| {
                if *over && !w.last_input_was_keyboard() && index != s.active {
                    s.active = index;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |s, _, w, cx| s.activate(action.clone(), w, cx)))
            .into_any_element()
    }
    fn list(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows(cx);
        if !rows.get(self.active).is_some_and(|r| r.action.is_some()) {
            self.active = rows.iter().position(|r| r.action.is_some()).unwrap_or(0);
        }
        let status = match &self.branches {
            None => Some("正在加载分支…".to_owned()),
            Some(Err(e)) => Some(e.clone()),
            Some(Ok(_)) if rows.is_empty() => Some("暂无分支".to_owned()),
            _ => None,
        };
        v_flex()
            .id("branch-list")
            .role(Role::ListBox)
            .aria_label("Git 分支")
            .p_1()
            .min_h_0()
            .max_h(px(300.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(rows.into_iter().enumerate().map(|row| self.row(row, cx)))
            .children(status.map(|msg| {
                div()
                    .id("branch-status")
                    .role(Role::Status)
                    .aria_label(msg.clone())
                    .text_sm()
                    .text_center()
                    .py_6()
                    .child(msg)
            }))
            .when(matches!(&self.branches, Some(Err(_))), |list| {
                list.child(Button::new("branch-reload").accessibility_label("重试").child("重试").on_click(
                    cx.listener(|s, _, _, cx| {
                        s.branches = None;
                        s.revision += 1;
                        s.load(true, cx);
                        cx.notify()
                    }),
                ))
            })
    }
}

impl Render for Picker {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let search = h_flex()
            .h(rems(2.5))
            .flex_shrink_0()
            .items_center()
            .px_3()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(Icon::from(IconName::Search).size(rems(1.)).text_color(cx.theme().muted_foreground))
            .child(Input::new(&self.query).aria_label("搜索分支").appearance(false).bordered(false).flex_1());
        v_flex()
            .id("branch-popup")
            .w(rems(20.))
            .max_w(w.viewport_size().width - px(16.))
            .max_h(w.viewport_size().height - px(16.))
            .rounded(rems(1.))
            .overflow_hidden()
            .border_1()
            .border_color(cx.theme().border)
            .shadow_lg()
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .on_key_down(cx.listener(Self::key))
            .child(search)
            .child(self.list(cx))
    }
}
