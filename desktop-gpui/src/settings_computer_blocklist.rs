use super::*;
use gpui_kit::component::ActiveTheme;
impl Computer {
    pub(super) fn add_entry(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.settings.is_null() {
            return;
        }
        if self
            .entry
            .update(cx, |input, cx| input.marked_text_range(w, cx).is_some())
        {
            return;
        }
        let value = self.entry.read(cx).value().trim().to_owned();
        if value.is_empty() {
            return;
        }
        let known = self.settings["blocklistDefaults"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|entry| {
                entry["names"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .chain(entry["name"].as_str())
                    .any(|name| name.to_lowercase() == value.to_lowercase())
                    || entry_name(entry).to_lowercase() == value.to_lowercase()
            });
        let removed = self.draft["blocklistRemoved"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if let Some(known) = known {
            if removed.contains(&known["key"]) {
                self.draft["blocklistRemoved"] = json!(removed
                    .into_iter()
                    .filter(|key| *key != known["key"])
                    .collect::<Vec<_>>());
            } else {
                self.duplicate = true;
                cx.notify();
                return;
            }
        } else {
            let mut custom = self.draft["blocklist"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            if custom
                .iter()
                .filter_map(Value::as_str)
                .any(|s| s.to_lowercase() == value.to_lowercase())
            {
                self.duplicate = true;
                cx.notify();
                return;
            }
            custom.push(value.into());
            self.draft["blocklist"] = custom.into();
        }
        self.entry
            .update(cx, |input, cx| input.set_value("", w, cx));
        self.duplicate = false;
        cx.notify();
    }
    pub(super) fn blocklist(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let disabled = self.settings.is_null() || self.busy;
        let removed = self.draft["blocklistRemoved"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let custom = self.draft["blocklist"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let count = removed.len();
        let restore = Button::new("restore-computer-blocklist")
            .ghost()
            .h_6()
            .px_2p5()
            .text_xs()
            .rounded(px(26.))
            .icon(IconName::RotateCcw)
            .label(label(&["settings", "blocklist", "restore"]))
            .disabled(disabled || (removed.is_empty() && custom.is_empty()))
            .on_click(cx.listener(|s, _, w, cx| s.restore_blocklist(w, cx)));
        let mut rows = v_flex()
            .rounded(rems(0.625))
            .border_1()
            .border_color(c.border)
            .overflow_hidden();
        for (i, entry) in self.settings["blocklistDefaults"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|entry| !removed.contains(&entry["key"]))
            .enumerate()
        {
            let key = entry["key"].clone();
            let title = entry_name(entry);
            let names = entry["names"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" · ");
            rows = rows.child(
                self.block_row((i, title, names), disabled, cx).child(
                    Button::new(("remove-default-block", i))
                        .ghost()
                        .size_7()
                        .rounded(px(26.))
                        .icon(IconName::X)
                        .accessibility_label("移除默认排除应用")
                        .tooltip("移除默认排除应用")
                        .disabled(disabled)
                        .on_click(cx.listener(move |s, _, _, cx| {
                            let mut removed = s.draft["blocklistRemoved"]
                                .as_array()
                                .cloned()
                                .unwrap_or_default();
                            removed.push(key.clone());
                            s.draft["blocklistRemoved"] = removed.into();
                            cx.notify();
                        })),
                ),
            );
        }
        for (i, value) in custom.iter().filter_map(Value::as_str).enumerate() {
            let value = value.to_owned();
            let remove = value.clone();
            rows = rows.child(
                self.block_row(
                    (i, value, label(&["settings", "blocklist", "custom"])),
                    disabled,
                    cx,
                )
                .child(
                    Button::new(("remove-custom-block", i))
                        .ghost()
                        .size_7()
                        .rounded(px(26.))
                        .icon(IconName::X)
                        .accessibility_label("移除自定义排除应用")
                        .tooltip("移除自定义排除应用")
                        .disabled(disabled)
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.draft["blocklist"] = json!(s.draft["blocklist"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter(|v| **v != remove)
                                .cloned()
                                .collect::<Vec<_>>());
                            cx.notify();
                        })),
                ),
            );
        }
        v_flex()
            .p_3()
            .gap_2()
            .border_t_1()
            .border_color(c.border)
            .child(heading(
                (
                    label(&["settings", "blocklist", "label"]),
                    label(&["settings", "blocklist", "hint"]),
                    None,
                ),
                Some(restore.into_any_element()),
                cx,
            ))
            .child(rows)
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Input::new(&self.entry).bg(cx.theme().input.opacity(0.3))
                            .h_8()
                            .rounded(px(26.))
                            .text_xs()
                            .aria_label("排除应用名称")
                            .disabled(disabled),
                    )
                    .child(
                        Button::new("add-computer-block")
                            .outline()
                            .h_8()
                            .px_3()
                            .text_sm()
                            .rounded(px(26.))
                            .icon(IconName::Plus)
                            .label(label(&["settings", "blocklist", "add"]))
                            .disabled(disabled || self.entry.read(cx).value().trim().is_empty())
                            .on_click(cx.listener(|s, _, w, cx| s.add_entry(w, cx))),
                    ),
            )
            .when(self.duplicate, |v| {
                v.child(
                    form::status(&label(&["settings", "blocklist", "duplicate"]), true, cx)
                        .text_xs(),
                )
            })
            .when(count > 0, |v| {
                v.child(
                    form::status(
                        &crate::native_language::count_label(&label(&["settings", "blocklist", "removedCount"]), count),
                        false,
                        cx,
                    )
                    .text_xs(),
                )
            })
    }
    fn block_row(
        &self,
        (_index, title, hint): (usize, String, String),
        _disabled: bool,
        cx: &App,
    ) -> Div {
        let c = Colors::get(cx);
        h_flex()
            .justify_between()
            .gap_3()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(c.border)
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_base()
                            .line_height(rems(1.5))
                            .font_family(cx.theme().mono_font_family.clone())
                            .truncate()
                            .text_color(c.muted_fg)
                            .child(hint),
                    ),
            )
    }
    fn restore_blocklist(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let custom = self.draft["blocklist"].as_array().map_or(0, Vec::len);
        let removed = self.draft["blocklistRemoved"]
            .as_array()
            .map_or(0, Vec::len);
        let message = format!(
            "{}\n{}\n{}",
            crate::native_language::count_label(&label(&["settings", "blocklist", "restoreConfirmAdded"]), custom),
            crate::native_language::count_label(&label(&["settings", "blocklist", "restoreConfirmRemoved"]), removed),
            label(&["settings", "blocklist", "restoreConfirmSave"])
        );
        let prompt = w.prompt(
            PromptLevel::Warning,
            &label(&["settings", "blocklist", "restoreConfirmTitle"]),
            Some(&message),
            &["取消", "恢复默认"],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if prompt.await.ok() == Some(1) {
                let _ = view.update(cx, |s, cx| {
                    if !s.busy {
                        s.draft["blocklist"] = json!([]);
                        s.draft["blocklistRemoved"] = json!([]);
                        s.duplicate = false;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }
}
fn entry_name(entry: &Value) -> String {
    let key = match entry["key"].as_str().unwrap_or_default() {
        "system-settings" => "systemSettings",
        "credential-prompts" => "credentialPrompts",
        "keychain" => "keychain",
        "passwords" => "passwords",
        _ => return entry["name"].as_str().unwrap_or_default().into(),
    };
    label(&["settings", "blocklist", "items", key])
}
