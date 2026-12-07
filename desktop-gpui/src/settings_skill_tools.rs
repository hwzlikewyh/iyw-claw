use super::*;
impl SkillPack {
    pub(super) fn tools_view(&self, w: &Window, cx: &Context<Self>) -> Div {
        let office = self.family == Family::Office;
        let viewport = f32::from(w.viewport_size().width);
        let width = viewport - if viewport >= 768. { 208. } else { 0. };
        let cards = div()
            .grid()
            .grid_cols(if !office && width >= 1024. { 2 } else { 1 })
            .gap_3()
            .children(
                self.tools
                    .iter()
                    .enumerate()
                    .map(|(i, info)| self.tool_card((i, info), cx)),
            );
        v_flex().child(cards).when(!office, |v| {
            v.child(
                h_flex()
                    .mt_3()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("internet-tool-config")
                            .outline()
                            .h_8()
                            .px_3()
                            .text_sm()
                            .line_height(rems(1.25))
                            .rounded(px(26.))
                            .icon(IconName::Settings)
                            .label(label(&["InternetToolsSettings", "configure"]))
                            .disabled(self.busy)
                            .on_click(cx.listener(|s, _, w, cx| {
                                let api = s.api.clone();
                                let config = cx.new(|cx| internet_config::Config::new(api, w, cx));
                                w.open_dialog(cx, move |dialog, _, _| {
                                    let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
                                    dialog
                                        .title(label(&[
                                            "InternetToolsSettings",
                                            "configDialog",
                                            "title",
                                        ]))
                                        .w(px(512.))
                                        .child(config.clone())
                                });
                            })),
                    )
                    .child(self.sync_button(cx)),
            )
        })
    }
    fn sync_button(&self, cx: &Context<Self>) -> Button {
        Button::new("sync-managed-skills")
            .outline()
            .h_8()
            .px_3()
            .text_sm()
            .line_height(rems(1.25))
            .rounded(px(26.))
            .icon(IconName::RefreshCw)
            .label("同步技能")
            .disabled(self.busy || !self.loaded)
            .on_click(cx.listener(|s, _, _, cx| s.run((s.family.sync(), json!({})), cx)))
    }
    fn tool_card(&self, (index, info): (usize, &Value), cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let office = self.family == Family::Office;
        let installed = info["installed"] == true;
        let update = info["updateRequired"] == true || info["status"] == "update_available";
        let error = string(info, "runtimeError");
        let healthy = installed && !update && error.is_empty();
        let color = if healthy {
            rgb(0x22c55e)
        } else {
            rgb(0xf59e0b)
        };
        let title = if office {
            "OfficeCLI-rust"
        } else if info["id"] == "agent_reach" {
            "Agent Reach"
        } else {
            "OpenCLI"
        };
        let state = if !installed {
            "notInstalled"
        } else if update {
            "updateRequired"
        } else if !error.is_empty() {
            "notRunnable"
        } else {
            "installed"
        };
        let status = if office {
            label(&["OfficeToolsSettings", "detection", state])
        } else {
            label(&[
                "InternetToolsSettings",
                if update { "updateAvailable" } else { state },
            ])
        };
        let metadata = v_flex()
            .flex_1()
            .min_w_0()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .border_1()
                            .border_color(if installed {
                                Hsla::from(color).opacity(0.4)
                            } else {
                                c.border
                            })
                            .rounded_full()
                            .px_1p5()
                            .text_size(rems(0.625))
                            .text_color(if installed { color.into() } else { c.muted_fg })
                            .child(status),
                    ),
            )
            .when(!office, |v| {
                v.child(
                    form::status(
                        &label(&["InternetToolsSettings", "expectedVersion"])
                            .replace("{version}", string(info, "expectedVersion")),
                        false,
                        cx,
                    )
                    .text_xs()
                    .line_height(rems(1.))
                    .mt_1(),
                )
            })
            .when(!string(info, "version").is_empty(), |v| {
                v.child(
                    form::status(string(info, "version"), false, cx)
                        .text_size(rems(0.6875))
                        .mt_1(),
                )
            })
            .when(office && !installed && self.loaded, |v| {
                v.child(
                    form::status(
                        &label(&["OfficeToolsSettings", "detection", "installHint"]),
                        false,
                        cx,
                    )
                    .text_xs()
                    .line_height(rems(1.))
                    .mt_1(),
                )
            })
            .when(!office && !string(info, "path").is_empty(), |v| {
                v.child(
                    form::status(string(info, "path"), false, cx)
                        .text_size(rems(0.625))
                        .mt_1(),
                )
            })
            .when(!error.is_empty(), |v| {
                v.child(
                    form::status(error, true, cx)
                        .text_size(rems(0.6875))
                        .mt_1p5(),
                )
            });
        h_flex()
            .when(office,|v|v.items_center()).when(!office,|v|v.items_start())
            .gap_4()
            .p_4()
            .border_1()
            .border_color(if installed {
                Hsla::from(color).opacity(0.3)
            } else {
                c.border
            })
            .bg(if installed {
                c.background.blend(Hsla::from(color).opacity(0.05))
            } else {
                c.panel
            })
            .when(office, |v| v.rounded(rems(0.625)))
            .child(metadata)
            .child(self.tool_actions((index, info), cx))
    }
    fn tool_actions(&self, (index, info): (usize, &Value), cx: &Context<Self>) -> Div {
        let office = self.family == Family::Office;
        let installed = info["installed"] == true;
        let update = info["updateRequired"] == true || info["status"] == "update_available";
        let tool = string(info, "id").to_owned();
        let install = tool.clone();
        let uninstall = tool.clone();
        let doctor = if tool == "agent_reach" {
            "internet_tools_agent_reach_doctor"
        } else {
            "internet_tools_opencli_doctor"
        };
        let mut actions = h_flex().flex_wrap().justify_end().gap_2();
        if installed && !office {
            actions = actions.child(
                Button::new(("diagnose-pack-tool", index))
                    .outline()
                    .h_8()
                    .px_3()
                    .text_sm()
                    .line_height(rems(1.25))
                    .rounded(px(26.))
                    .icon(IconName::Stethoscope)
                    .label(if tool == "agent_reach" {
                        label(&["InternetToolsSettings", "runDoctor"])
                    } else {
                        label(&["InternetToolsSettings", "checkConnection"])
                    })
                    .disabled(self.busy)
                    .on_click(cx.listener(move |s, _, _, cx| s.run((doctor, json!({})), cx))),
            );
        }
        if !office || !installed || update {
            actions = actions.child(
                Button::new(("install-pack-tool", index))
                    .primary()
                    .h_8()
                    .px_3()
                    .text_sm()
                    .line_height(rems(1.25))
                    .rounded(px(26.))
                    .icon(if update {
                        IconName::RefreshCw
                    } else {
                        IconName::Download
                    })
                    .label(if office {
                        label(&[
                            "OfficeToolsSettings",
                            "detection",
                            if update { "update" } else { "install" },
                        ])
                    } else {
                        label(&[
                            "InternetToolsSettings",
                            if update {
                                "update"
                            } else if installed {
                                "repair"
                            } else {
                                "install"
                            },
                        ])
                    })
                    .disabled(self.busy)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.run(
                            if office {
                                (
                                    "officecli_install",
                                    json!({"taskId":uuid::Uuid::new_v4().to_string()}),
                                )
                            } else {
                                ("internet_tool_install", json!({"tool":install}))
                            },
                            cx,
                        )
                    })),
            );
        }
        if installed {
            if office {
                actions = actions.child(self.sync_button(cx));
            }
            actions = actions.child(
                Button::new(("uninstall-pack-tool", index))
                    .outline()
                    .h_8()
                    .px_3()
                    .text_sm()
                    .line_height(rems(1.25))
                    .rounded(px(26.))
                    .icon(IconName::Trash)
                    .label(if office {
                        label(&["OfficeToolsSettings", "detection", "uninstall"])
                    } else {
                        label(&["InternetToolsSettings", "uninstall"])
                    })
                    .disabled(self.busy)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.run(
                            if office {
                                ("officecli_uninstall", json!({}))
                            } else {
                                (
                                    "internet_tool_uninstall",
                                    json!({"tool":uninstall,"removeConfig":false}),
                                )
                            },
                            cx,
                        )
                    })),
            );
        }
        actions
    }
}
