use super::*;
impl Entries {
    pub(super) fn entry_row(&self, (index, entry): (usize, &Value), cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let disabled = self.disabled(cx);
        let id = entry["id"].as_str().unwrap_or_default().to_owned();
        let editing = self.editors.get(&id);
        let original = entry["content"].as_str().unwrap_or_default();
        let content = if let Some(input) = editing {
            Textarea::new(input)
                .bg(cx.theme().input.opacity(0.3))
                .min_h(rems(6.))
                .text_sm()
                .rounded(rems(0.875))
                .aria_label(label(&["entries", "edit"]))
                .disabled(disabled)
                .into_any_element()
        } else {
            div().text_sm().line_height(rems(1.5)).child(original.to_owned()).into_any_element()
        };
        let actions = if entry["cloudOnly"] == true {
            h_flex()
        } else if let Some(input) = editing {
            let text = input.read(cx).value();
            let can_save = !text.trim().is_empty() && text.as_str() != original;
            let entry = entry.clone();
            h_flex()
                .gap_1()
                .child(
                    Button::new(("save-memory-entry", index))
                        .ghost()
                        .size_9()
                        .rounded(px(26.))
                        .icon(IconName::Check)
                        .tooltip(label(&["entries", "save"]))
                        .accessibility_label(label(&["entries", "save"]))
                        .disabled(disabled || !can_save)
                        .on_click(cx.listener(move |s, _, _, cx| s.save_entry(&entry, cx))),
                )
                .child(
                    Button::new(("cancel-memory-entry", index))
                        .ghost()
                        .size_9()
                        .rounded(px(26.))
                        .icon(IconName::X)
                        .tooltip(label(&["entries", "cancel"]))
                        .accessibility_label(label(&["entries", "cancel"]))
                        .disabled(disabled)
                        .on_click(cx.listener({
                            let id = id.clone();
                            move |s, _, _, cx| {
                                s.editors.remove(&id);
                                cx.emit(EditingChanged);
                                cx.notify();
                            }
                        })),
                )
        } else {
            self.entry_actions((index, entry), cx)
        };
        let active = entry["active"] == true;
        let mut meta = v_flex().gap_1().text_xs().text_color(c.muted_fg).child(
            h_flex()
                .flex_wrap()
                .gap_x_3()
                .gap_y_1()
                .when(entry["generated"] == true, |v| v.child(label(&["entries", "generated"])))
                .child(
                    div()
                        .text_color(if active { rgb(0x047857) } else { rgb(0xb45309) })
                        .child(label(&["entries", if active { "active" } else { "inactive" }])),
                )
                .child(label(&[
                    "entries",
                    if entry["scopeType"] == "global" { "globalScope" } else { "workspaceScope" },
                ])),
        );
        if entry["sources"].as_array().is_some_and(|v| !v.is_empty()) {
            let expanded = self.expanded.contains(&id);
            let key = id.clone();
            meta = meta
                .child(
                    Button::new(("memory-entry-sources", index))
                        .ghost()
                        .h_6()
                        .px_0()
                        .text_xs()
                        .icon(if expanded { IconName::ChevronDown } else { IconName::ChevronRight })
                        .label(label(&["entries", "sources"]))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if !s.expanded.remove(&key) {
                                s.expanded.insert(key.clone());
                            }
                            cx.notify();
                        })),
                )
                .when(expanded, |v| {
                    v.child(
                        v_flex().gap_1().font_family(cx.theme().mono_font_family.clone()).children(
                            entry["sources"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Value::as_str)
                                .map(|text| div().child(text.to_owned())),
                        ),
                    )
                });
        }
        v_flex()
            .gap_2()
            .py_3()
            .border_b_1()
            .border_color(c.border)
            .child(
                h_flex()
                    .when(self.owner.upgrade().is_some_and(|o| o.read(cx).content_width < 640.), |v| v.flex_col())
                    .items_start()
                    .gap_2()
                    .child(div().min_w_0().flex_1().child(content))
                    .child(actions),
            )
            .child(meta)
            .children(self.cloud_controls((index, entry), cx))
    }
    fn entry_actions(&self, (index, entry): (usize, &Value), cx: &Context<Self>) -> Div {
        let disabled = self.disabled(cx) || self.editing();
        let active = entry["active"] == true;
        let edit = std::rc::Rc::new(entry.clone());
        let toggle = edit.clone();
        let forget = edit.clone();
        let api = self.api.clone();
        let owner = self.owner.clone();
        let record = edit.clone();
        h_flex()
            .gap_1()
            .flex_shrink_0()
            .child(
                Button::new(("memory-entry-history", index))
                    .ghost()
                    .size_9()
                    .rounded(px(26.))
                    .icon(crate::sidebar_controls::icon(include_bytes!("../assets/sidebar/History.svg"), 16.))
                    .tooltip(label(&["authority", "history"]))
                    .accessibility_label(label(&["authority", "history"]))
                    .on_click(move |_, w, cx| {
                        history::History::open((api.clone(), owner.clone(), (*record).clone()), w, cx)
                    }),
            )
            .child(
                Button::new(("edit-memory-entry", index))
                    .ghost()
                    .size_9()
                    .rounded(px(26.))
                    .icon(IconName::Pencil)
                    .tooltip(label(&["entries", "edit"]))
                    .accessibility_label(label(&["entries", "edit"]))
                    .disabled(disabled || !active)
                    .on_click(cx.listener(move |s, _, w, cx| s.edit((*edit).clone(), w, cx))),
            )
            .child(
                Button::new(("toggle-memory-entry", index))
                    .ghost()
                    .size_9()
                    .rounded(px(26.))
                    .icon(if active { IconName::Pause } else { IconName::RotateCcw })
                    .tooltip(label(&["entries", if active { "disable" } else { "restore" }]))
                    .accessibility_label(label(&["entries", if active { "disable" } else { "restore" }]))
                    .disabled(disabled)
                    .on_click(cx.listener(move |s, _, _, cx| s.toggle(&toggle, cx))),
            )
            .child(
                Button::new(("forget-memory-entry", index))
                    .ghost()
                    .size_9()
                    .rounded(px(26.))
                    .icon(IconName::Trash)
                    .tooltip(label(&["entries", "forget"]))
                    .accessibility_label(label(&["entries", "forget"]))
                    .disabled(disabled)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        deletion::Deletion::open(
                            s.api.clone(),
                            s.owner.clone(),
                            Some(
                                json!({"id":forget["id"],"document":s.document,"expectedRevision":s.data["revision"]}),
                            ),
                            w,
                            cx,
                        )
                    })),
            )
    }
}
