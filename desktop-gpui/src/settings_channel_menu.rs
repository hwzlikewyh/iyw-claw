use super::*;
impl Channels {
    pub(super) fn more_menu(
        &self,
        row: &Value,
        connected: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let owner = cx.weak_entity();
        let channel = row.clone();
        let id = row["id"].as_i64().unwrap_or_default();
        Button::new(SharedString::from(format!("channel-menu-{id}")))
            .ghost()
            .size_8()
            .rounded(px(26.))
            .icon(IconName::Ellipsis)
            .accessibility_label(label(&["market", "moreActions"]))
            .tooltip(label(&["market","moreActions"]))
            .disabled(self.busy.contains(&id))
            .dropdown_menu(move |mut menu, _, _| {
                for (action, caption, icon) in [
                    (
                        "runtime",
                        label(&["runtime", "title"]),
                        IconName::MessageSquare,
                    ),
                    ("test", label(&["test"]), IconName::Zap),
                    ("qr", label(&["qr", "reconnect"]), IconName::ScanLine),
                    (
                        "loop",
                        if channel["channel_type"] == "wecom_agent" {
                            label(&["market", "wecomAgent", "manualLoopRequired"])
                        } else {
                            label(&["fullLoop"])
                        },
                        IconName::RefreshCw,
                    ),
                    ("edit", label(&["editChannel"]), IconName::Pencil),
                    ("delete", label(&["delete"]), IconName::Trash),
                ] {
                    let kind = channel["channel_type"].as_str().unwrap_or_default();
                    if action == "qr"
                        && !matches!(kind, "weixin" | "wecom_ai_bot" | "dingtalk" | "lark")
                    {
                        continue;
                    }
                    let disabled = (action == "loop"
                        && (channel["enabled"] != true || kind == "wecom_agent"))
                        || (action == "edit" && connected && kind != "wecom_agent");
                    if action == "delete" {
                        menu = menu.separator();
                    }
                    let (owner, channel) = (owner.clone(), channel.clone());
                    menu = menu.item(
                        PopupMenuItem::new(caption)
                            .icon(icon)
                            .disabled(disabled)
                            .on_click(move |_, w, cx| {
                                let _ = owner.update(cx, |s, cx| match action {
                                    "runtime" => s.select("runtime", Some(id), w, cx),
                                    "test" => s.run(
                                        channel.clone(),
                                        ("test_chat_channel", json!({"id":id})),
                                        w,
                                        cx,
                                    ),
                                    "qr" => s.authorize(channel.clone(), w, cx),
                                    "loop" => s.run(
                                        channel.clone(),
                                        ("full_loop_chat_channel", json!({"id":id})),
                                        w,
                                        cx,
                                    ),
                                    "edit" => {
                                        if channel["channel_type"] == "wecom_agent" {
                                            wecom::Wizard::open(
                                                (s.host(cx), Some(channel.clone())),
                                                w,
                                                cx,
                                            );
                                        } else {
                                            setup::Setup::open(
                                                (
                                                    s.host(cx),
                                                    text_value(&channel, "channel_type"),
                                                    Some(channel.clone()),
                                                    setup::Mode::Edit,
                                                ),
                                                w,
                                                cx,
                                            );
                                        }
                                    }
                                    _ => s.confirm_delete(channel.clone(), w, cx),
                                });
                            }),
                    );
                }
                menu
            })
    }
    pub(in super::super) fn confirm_delete(&self, channel: Value, w: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        let pending = draft(&channel);
        let title = if pending {
            label(&["market", "abandonTitle"])
        } else {
            label(&["deleteConfirmTitle"])
        };
        let message = if pending {
            label(&["market", "abandonDescription"])
        } else {
            label(&["deleteConfirmMessage"])
        };
        w.open_dialog(cx, move |dialog, _, cx| {
            let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
            let (owner, channel) = (owner.clone(), channel.clone());
            dialog
                .title(title.clone())
                .child(form::status(&message, false, cx))
                .child(
                    h_flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("cancel-channel-delete")
                                .outline()
                                .h_9()
                                .px_3()
                                .rounded(px(26.))
                                .label(label(&["cancel"]))
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        )
                        .child(
                            Button::new("confirm-channel-delete")
                                .primary()
                                .h_9()
                                .px_3()
                                .rounded(px(26.))
                                .label(if pending {
                                    label(&["market", "abandonDraft"])
                                } else {
                                    label(&["delete"])
                                })
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    let _ = owner.update(cx, |s, cx| {
                                        s.run(
                                            channel.clone(),
                                            ("delete_chat_channel", json!({"id":channel["id"]})),
                                            w,
                                            cx,
                                        )
                                    });
                                }),
                        ),
                )
        });
    }
}
