use super::*;

impl Question {
    pub(super) fn field_ui(&self, i: usize, locked: bool, cx: &Context<Self>) -> Div {
        let f = &self.fields[i];
        let c = Colors::get(cx);
        let control = f.spec.control();
        let label = h_flex()
            .gap_2()
            .items_start()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(f.spec.question.clone())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(text(if f.spec.optional { "选填" } else { "必填" })),
            );
        let mut row = v_flex().min_w_0().gap_2().child(label);
        row = match control {
            "radio" | "checkbox" => row.child(self.choices(i, locked, cx)),
            "select" | "combobox" => row.child(self.select_field(i, locked, cx)),
            "repeat" => row.child(self.repeat_field(i, locked, cx)),
            "switch" => row.child(self.switch_field(i, locked, cx)),
            "date" => row.child(self.date_input(i, locked, cx)),
            _ => row.child(self.text_field(i, locked, cx)),
        };
        row.when_some(f.error, |v, e| {
            v.child(div().text_xs().text_color(c.danger()).child(text(e)))
        })
    }
    fn text_field(&self, i: usize, locked: bool, cx: &Context<Self>) -> Div {
        let f = &self.fields[i];
        let c = Colors::get(cx);
        let label = f.spec.header.clone();
        match &f.editor {
            Editor::Long(editor) => div().child(
                Textarea::new(editor)
                    .aria_label(label)
                    .disabled(locked)
                    .rounded(px(8.))
                    .h(px(70.))
                    .text_xs()
                    .bg(c.background)
                    .border_color(c.border),
            ),
            Editor::Short(editor) => h_flex()
                .child(
                    div().flex_1().child(Styled::h(
                        Input::new(editor)
                            .aria_label(label)
                            .disabled(locked)
                            .rounded(px(8.))
                            .text_xs()
                            .bg(c.background)
                            .border_color(c.border),
                        px(32.),
                    )),
                )
                .when(f.spec.secret, |r| {
                    let label = if f.revealed {
                        "隐藏内容"
                    } else {
                        "显示内容"
                    };
                    r.child(
                        button(("question-reveal", i), label, c)
                            .disabled(locked)
                            .on_click(cx.listener(move |s, _, w, cx| {
                                let f = &mut s.fields[i];
                                f.revealed = !f.revealed;
                                if let Editor::Short(e) = &f.editor {
                                    e.update(cx, |state, cx| state.set_masked(!f.revealed, w, cx));
                                }
                                cx.notify();
                            })),
                    )
                }),
        }
    }
    fn choices(&self, i: usize, locked: bool, cx: &Context<Self>) -> Div {
        let f = &self.fields[i];
        let c = Colors::get(cx);
        let mut rows = v_flex().gap_2();
        for (n, o) in f.spec.options.iter().enumerate() {
            let chosen = f.chosen.contains(&o.label);
            let raw = o.label.clone();
            let display = choice_text(&raw);
            let info = v_flex()
                .min_w_0()
                .flex_1()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(text(display.clone())),
                )
                .when(!o.description.is_empty(), |v| {
                    v.child(
                        div()
                            .text_xs()
                            .text_color(c.muted_fg)
                            .child(text(o.description.clone())),
                    )
                });
            let mark = if f.spec.multi_select {
                div()
                    .size(px(14.))
                    .rounded(px(3.))
                    .border_1()
                    .border_color(c.border)
                    .when(chosen, |v| {
                        v.bg(c.primary)
                            .child(glyph("check", 12.).text_color(white()))
                    })
            } else {
                h_flex()
                    .size(px(14.))
                    .justify_center()
                    .border_1()
                    .border_color(c.border)
                    .rounded_full()
                    .when(chosen, |v| {
                        v.child(div().size(px(8.)).rounded_full().bg(c.primary))
                    })
            };
            let option = Button::new((SharedString::from(format!("question-{i}")), n))
                .accessibility_label(raw.clone())
                .selected(chosen)
                .disabled(locked)
                .flex()
                .items_start()
                .justify_start()
                .gap(px(10.))
                .p(px(10.))
                .rounded(px(8.))
                .border_1()
                .border_color(if chosen { c.primary } else { c.border })
                .when(chosen, |v| v.bg(c.primary.opacity(0.1)))
                .child(mark)
                .child(info)
                .on_click(cx.listener(move |s, _, w, cx| s.choose(i, raw.clone(), w, cx)));
            rows = rows.child(option);
            if chosen {
                for child in self.inline_children(i, &o.label, cx) {
                    rows = rows.child(
                        div()
                            .pl_8()
                            .pr_3()
                            .pb_3()
                            .child(self.field_ui(child, locked, cx)),
                    );
                }
            }
        }
        if f.spec.input.as_ref().is_none_or(|s| s.allow_other) {
            rows = rows.child(
                button(("question-other", i), "自定义回答 / 补充说明", c)
                    .disabled(locked)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.fields[i].extra = !s.fields[i].extra;
                        cx.notify();
                    })),
            );
            if f.extra || !f.value(cx).is_empty() {
                rows = rows.child(self.text_field(i, locked, cx));
            }
        }
        rows
    }
}

pub(super) fn choice_text(s: &str) -> String {
    let v = s.trim_end();
    const END: &str = "(recommended)";
    if v.len() > END.len()
        && v.get(v.len() - END.len()..)
            .is_some_and(|p| p.eq_ignore_ascii_case(END))
    {
        format!("{}  推荐", v[..v.len() - END.len()].trim_end())
    } else {
        s.to_owned()
    }
}
