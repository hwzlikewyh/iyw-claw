use super::view::warning;
use super::*;
impl Backup {
    pub(super) fn restore_view(&self, cx: &Context<Self>) -> Div {
        let mut body = v_flex().gap_4().child(
            h_flex()
                .flex_wrap()
                .gap_2()
                .child(
                    Button::new("choose-backup")
                        .outline()
                        .h_8()
                        .px_3()
                        .text_sm()
                        .line_height(rems(1.25))
                        .rounded(px(26.))
                        .label(label(&["BackupSettings", "restore", "selectFile"]))
                        .disabled(self.busy)
                        .on_click(cx.listener(|s, _, w, cx| s.pick(w, cx))),
                )
                .child(
                    form::status(&self.filename, false, cx)
                        .text_xs()
                        .line_height(rems(1.)),
                ),
        );
        if self.preview["needsPassphrase"] == true {
            body = body.child(
                v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .line_height(rems(1.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(label(&["BackupSettings", "restore", "passphrasePrompt"])),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Input::new(&self.restore_pass).bg(cx.theme().input.opacity(0.3))
                                    .h_9()
                                    .rounded(px(26.))
                                    .aria_label("恢复口令")
                                    .disabled(self.busy),
                            )
                            .child(
                                Button::new("inspect-backup")
                                    .secondary()
                                    .h_8()
                                    .px_3()
                                    .text_sm()
                                    .line_height(rems(1.25))
                                    .rounded(px(26.))
                                    .label(label(&["BackupSettings", "restore", "unlock"]))
                                    .disabled(
                                        self.busy || self.restore_pass.read(cx).value().is_empty(),
                                    )
                                    .on_click(cx.listener(|s, _, _, cx| s.inspect(cx))),
                            ),
                    ),
            );
        }
        if !self.preview["manifest"].is_null() {
            body = body.child(self.preview_view(cx));
            if self.preview["manifest"]["includesExternalTranscripts"] == true
                && self.preview["compatible"] == true
            {
                body = body.child(self.external_view(cx));
            }
            body = body
                .child(warning(
                    &label(&["BackupSettings", "restore", "replaceWarning"]),
                    true,
                    cx,
                ))
                .child(
                    Button::new("restore-backup")
                        .primary()
                        .h_8()
                        .px_3()
                        .text_sm()
                        .line_height(rems(1.25))
                        .rounded(px(26.))
                        .label(label(&["BackupSettings", "restore", "button"]))
                        .disabled(self.busy || self.preview["compatible"] != true)
                        .on_click(cx.listener(|s, _, w, cx| s.restore(w, cx))),
                );
        }
        body
    }
    fn preview_view(&self, cx: &App) -> Div {
        let c = Colors::get(cx);
        let manifest = &self.preview["manifest"];
        let mut body = v_flex()
            .p_3()
            .gap_1p5()
            .rounded_md()
            .border_1()
            .border_color(c.border)
            .bg(c.muted.opacity(0.2))
            .text_xs()
            .line_height(rems(1.))
            .child(
                h_flex()
                    .gap_2()
                    .child(div().font_weight(FontWeight::MEDIUM).child(label(&[
                        "BackupSettings",
                        "restore",
                        "preview",
                        "title",
                    ])))
                    .child(label(&[
                        "BackupSettings",
                        "restore",
                        "preview",
                        if self.preview["compatible"] == true {
                            "compatible"
                        } else {
                            "incompatible"
                        },
                    ])),
            )
            .child(
                form::status(
                    &label(&["BackupSettings", "restore", "preview", "createdAt"]).replace(
                        "{value}",
                        manifest["createdAt"].as_str().unwrap_or_default(),
                    ),
                    false,
                    cx,
                )
                .text_xs()
                .line_height(rems(1.)),
            )
            .child(
                form::status(
                    &label(&["BackupSettings", "restore", "preview", "appVersion"]).replace(
                        "{value}",
                        manifest["appVersion"].as_str().unwrap_or_default(),
                    ),
                    false,
                    cx,
                )
                .text_xs()
                .line_height(rems(1.)),
            );
        if self.preview["compatible"] != true {
            body = body.child(
                form::status(
                    &label(&["BackupSettings", "restore", "preview", "incompatibleHint"]),
                    true,
                    cx,
                )
                .text_xs()
                .line_height(rems(1.)),
            );
        }
        let complete = manifest["includesExternalTranscripts"] == true
            && manifest["entries"]
                .as_array()
                .is_some_and(|entries| entries.iter().any(|e| e["path"] == "backup-paths.json"));
        if !complete {
            body = body.child(
                form::status(
                    &label(&["BackupSettings", "restore", "legacyWarning"]),
                    false,
                    cx,
                )
                .text_xs()
                .line_height(rems(1.)),
            );
        }
        body.child(
            form::status(
                &label(&["BackupSettings", "restore", "projectNote"]),
                false,
                cx,
            )
            .text_xs()
            .line_height(rems(1.)),
        )
    }
    fn external_view(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let owner = cx.weak_entity();
        let choices = [
            ("skip", "modeSkip"),
            ("side_location", "modeSide"),
            ("original_locations", "modeOriginal"),
        ];
        let caption = choices
            .iter()
            .find(|(key, _)| *key == self.mode)
            .map(|(_, label)| *label)
            .unwrap_or("modeOriginal");
        let select = Button::new("external-restore-location")
            .outline()
            .h_8()
            .w_full()
            .px_3()
            .text_xs()
            .line_height(rems(1.))
            .rounded(px(26.))
            .label(label(&["BackupSettings", "restore", "external", caption]))
            .disabled(self.busy)
            .dropdown_menu(move |mut menu, _, _| {
                for (mode, caption) in choices {
                    let owner = owner.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label(&[
                            "BackupSettings",
                            "restore",
                            "external",
                            caption,
                        ]))
                        .on_click(move |_, _, cx| {
                            let _ = owner.update(cx, |s, cx| {
                                s.mode = mode;
                                cx.notify();
                            });
                        }),
                    );
                }
                menu
            });
        v_flex()
            .gap_2()
            .p_3()
            .border_1()
            .border_color(c.border)
            .rounded_md()
            .bg(c.muted.opacity(0.2))
            .child(
                div()
                    .text_xs()
                    .line_height(rems(1.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(label(&["BackupSettings", "restore", "external", "title"])),
            )
            .child(
                form::status(
                    &label(&["BackupSettings", "restore", "external", "hint"]),
                    false,
                    cx,
                )
                .text_size(rems(0.6875)),
            )
            .child(select)
            .when(self.mode == "original_locations", |v| {
                v.child(
                    form::status(
                        &label(&[
                            "BackupSettings",
                            "restore",
                            "external",
                            if self.conflicts.is_empty() {
                                "noConflicts"
                            } else {
                                "conflictCount"
                            },
                        ])
                        .replace("{count}", &self.conflicts.len().to_string()),
                        false,
                        cx,
                    )
                    .text_size(rems(0.6875)),
                )
                .child(
                    form::row(
                        &label(&["BackupSettings", "restore", "external", "forceOverwrite"]),
                        &label(&[
                            "BackupSettings",
                            "restore",
                            "external",
                            "forceOverwriteHint",
                        ]),
                        Switch::new("backup-overwrite")
                            .checked(self.overwrite)
                            .disabled(self.busy)
                            .accessibility_label("覆盖已存在的文件")
                            .on_click(cx.listener(|s, value, _, cx| {
                                s.overwrite = *value;
                                cx.notify();
                            })),
                        cx,
                    )
                    .px_0()
                    .py_0(),
                )
            })
    }
}
