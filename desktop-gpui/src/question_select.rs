use super::controls::choice_text;
use super::*;
use gpui_kit::component::{switch::Switch, Disableable};
impl Question {
    pub(super) fn select_field(&self, i: usize, locked: bool, cx: &Context<Self>) -> Div {
        let f = &self.fields[i];
        let c = Colors::get(cx);
        let mut row = v_flex().gap_1().child(
            Button::new(("question-select", i))
                .accessibility_label(f.spec.header.clone())
                .disabled(locked)
                .min_h(px(32.))
                .px_3()
                .border_1()
                .border_color(c.border)
                .rounded(px(8.))
                .child(text(
                    f.chosen
                        .first()
                        .map_or_else(|| "请选择".into(), |s| choice_text(s)),
                ))
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.fields[i].show_choices = !s.fields[i].show_choices;
                    cx.notify();
                })),
        );
        if !f.show_choices {
            return row;
        }
        let mut options = v_flex()
            .id(("question-options", i))
            .max_h(px(208.))
            .overflow_y_scroll();
        let filter = f
            .query
            .as_ref()
            .map(|q| q.read(cx).value().to_lowercase())
            .unwrap_or_default();
        if let Some(q) = &f.query {
            row = row.child(Input::new(q).aria_label("搜索选项…"));
        }
        let mut found = false;
        for (n, o) in f
            .spec
            .options
            .iter()
            .enumerate()
            .filter(|(_, v)| v.label.to_lowercase().contains(&filter))
        {
            found = true;
            let label = o.label.clone();
            options = options.child(
                button(
                    (SharedString::from(format!("select-{i}")), n),
                    choice_text(&label),
                    c,
                )
                .disabled(locked)
                .on_click(cx.listener(move |s, _, w, cx| {
                    if s.fields[i].chosen.contains(&label) {
                        s.fields[i].show_choices = false;
                        cx.notify();
                    } else {
                        s.choose(i, label.clone(), w, cx);
                    }
                })),
            );
        }
        if !found {
            options = options.child(text("没有匹配的选项"));
        }
        row.child(options)
    }
    pub(super) fn switch_field(&self, i: usize, locked: bool, cx: &Context<Self>) -> Div {
        let f = &self.fields[i];
        let c = Colors::get(cx);
        let value = f.labels(cx).first().map(|label| {
            f.spec
                .input
                .as_ref()
                .and_then(|s| s.values.get(label))
                .unwrap_or(label)
                .to_owned()
        });
        let checked = value.as_deref() == Some("true");
        h_flex()
            .gap_3()
            .child(
                Switch::new(("question-switch", i))
                    .accessibility_label(f.spec.header.clone())
                    .checked(checked)
                    .disabled(locked)
                    .on_change(cx.listener(move |s, v, w, cx| s.set_bool(i, *v, w, cx))),
            )
            .child(text(if value.is_none() {
                "未填写"
            } else if checked {
                "是"
            } else {
                "否"
            }))
            .when(value.is_none(), |r| {
                r.child(
                    button(("question-no", i), "否", c)
                        .disabled(locked)
                        .on_click(cx.listener(move |s, _, w, cx| s.set_bool(i, false, w, cx))),
                )
            })
    }
    fn set_bool(&mut self, i: usize, v: bool, w: &mut Window, cx: &mut Context<Self>) {
        let f = &mut self.fields[i];
        let raw = v.to_string();
        let choice = f
            .spec
            .options
            .iter()
            .find(|o| {
                f.spec
                    .input
                    .as_ref()
                    .and_then(|s| s.values.get(&o.label))
                    .unwrap_or(&o.label)
                    == &raw
            })
            .map(|o| o.label.clone());
        if let Some(label) = choice {
            self.choose(i, label, w, cx);
        } else {
            f.set_value(raw, w, cx);
            cx.notify();
        }
    }
    pub(super) fn repeat_field(&self, i: usize, locked: bool, cx: &Context<Self>) -> Div {
        let f = &self.fields[i];
        let c = Colors::get(cx);
        let Some(ui) = &f.spec.ui else { return div() };
        let mut box_ = v_flex().gap_2();
        for (n, row) in f.repeating.iter().enumerate() {
            let mut cells = h_flex()
                .flex_wrap()
                .gap_2()
                .p_2()
                .border_1()
                .border_color(c.border)
                .rounded(px(8.));
            for col in &ui.columns {
                if let Some(editor) = row.get(&col.id) {
                    cells = cells.child(
                        v_flex()
                            .flex_1()
                            .min_w(px(80.))
                            .child(text(col.label.clone()))
                            .child(Input::new(editor).disabled(locked).aria_label(format!(
                                "第 {} 项：{}",
                                n + 1,
                                col.label
                            ))),
                    );
                }
            }
            box_ = box_.child(
                cells.child(
                    button(
                        (SharedString::from(format!("repeat-{i}")), n),
                        format!("移除第 {} 项", n + 1),
                        c,
                    )
                    .disabled(locked)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.fields[i].repeating.remove(n);
                        s.fields[i].error = None;
                        cx.notify();
                    })),
                ),
            );
        }
        box_.child(
            button(("repeat-add", i), "添加一项", c)
                .disabled(
                    locked || f.repeating.len() >= ui.max_rows.unwrap_or(MAX_ROWS).min(MAX_ROWS),
                )
                .on_click(cx.listener(move |s, _, w, cx| {
                    s.fields[i].add_row(&BTreeMap::new(), w, cx);
                    cx.notify();
                })),
        )
    }
}
