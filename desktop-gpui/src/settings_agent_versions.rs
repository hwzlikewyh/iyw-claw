use super::*;

impl Agents {
    pub(super) fn load_versions(&mut self, refresh: bool, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            return;
        }
        self.generation += 1;
        let (generation, selected, api) =
            (self.generation, self.selected.clone(), self.api.clone());
        self.loading_version = true;
        self.version_error = None;
        self.snapshot = Value::Null;
        self.history.clear();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let command = if refresh {
                        "agent_version_center_refresh"
                    } else {
                        "agent_version_center_snapshot"
                    };
                    let snapshot = api.call::<Value>(command, json!({}))?;
                    let inventory = snapshot["agents"]
                        .as_array()
                        .and_then(|items| items.iter().find(|i| i["agentType"] == selected));
                    let channel = inventory
                        .map(|i| i["updateChannel"].clone())
                        .unwrap_or(Value::Null);
                    let history = api.call::<Value>(
                        "agent_version_center_agent_history",
                        json!({"agentType":selected,"channel":channel}),
                    );
                    Ok::<_, String>((snapshot, history))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                s.loading_version = false;
                match result {
                    Ok((snapshot, history)) => {
                        s.snapshot = snapshot;
                        match history {
                            Ok(value) => {
                                s.history = value["items"].as_array().cloned().unwrap_or_default()
                            }
                            Err(error) => s.version_error = Some(error),
                        }
                        s.merge_versions();
                    }
                    Err(error) => s.version_error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn merge_versions(&mut self) {
        let mut versions: Vec<String> = self.inventory()["installations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|i| i["verified"] == true)
            .filter_map(|i| i["version"].as_str().map(str::to_owned))
            .collect();
        if let Some(version) = self.agent().and_then(|a| a["registry_version"].as_str()) {
            versions.push(version.into());
        }
        for version in versions {
            if semver::Version::parse(&version).is_ok()
                && !self.history.iter().any(|i| i["version"] == version)
            {
                self.history
                    .push(json!({"version":version,"pinnable":false,"recommended":false}));
            }
        }
        self.history.sort_by(|a, b| {
            semver::Version::parse(b["version"].as_str().unwrap_or(""))
                .ok()
                .cmp(&semver::Version::parse(a["version"].as_str().unwrap_or("")).ok())
        });
        if !self.history.iter().any(|i| i["version"] == self.version) {
            let next = [
                self.platform()["recommendedVersion"].as_str(),
                self.inventory()["activeVersion"].as_str(),
            ]
            .into_iter()
            .flatten()
            .find(|v| self.history.iter().any(|i| i["version"] == *v))
            .or_else(|| self.history.first().and_then(|i| i["version"].as_str()))
            .unwrap_or("")
            .to_owned();
            self.version = next;
        }
    }
    pub(super) fn installed(&self, version: &str) -> bool {
        self.inventory()["installations"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|i| i["verified"] == true && i["version"] == version)
    }
    pub(super) fn version_view(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        if self.inventory().is_null() {
            return v_flex().border_b_1().border_color(c.border).pb_4().child(
                h_flex().min_h(rems(4.)).justify_center().child(
                    form::status(
                        self.version_error.as_deref().unwrap_or("加载版本信息…"),
                        self.version_error.is_some(),
                        cx,
                    )
                    .text_xs()
                    .line_height(rems(1.)),
                ),
            );
        }
        let disabled = self.busy || self.loading_version || self.platform()["status"] == "disabled";
        let header = h_flex()
            .items_start()
            .justify_between()
            .gap_3()
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .font_weight(FontWeight::MEDIUM)
                            .child(label(&["versionCenter", "title"])),
                    )
                    .child(
                        form::status(&label(&["versionCenter", "description"]), false, cx)
                            .mt_1()
                            .text_xs()
                            .line_height(rems(1.)),
                    ),
            )
            .child(
                Button::new("refresh-versions")
                    .ghost()
                    .size_8()
                    .rounded(px(26.))
                    .icon(IconName::RefreshCw)
                    .accessibility_label(label(&["versionCenter", "refresh"]))
                    .tooltip(label(&["versionCenter", "refresh"]))
                    .disabled(self.busy || self.loading_version)
                    .on_click(cx.listener(|s, _, _, cx| s.load_versions(true, cx))),
            );
        let inventory = self.inventory();
        let details = div()
            .grid()
            .grid_cols(2)
            .gap_2()
            .child(datum(
                &label(&["versionCenter", "active"]),
                &inventory["activeVersion"],
                cx,
            ))
            .child(datum(
                &label(&["versionCenter", "recommended"]),
                &self.platform()["recommendedVersion"],
                cx,
            ))
            .child(datum(
                &label(&["versionCenter", "pinned"]),
                &inventory["pinnedVersion"],
                cx,
            ))
            .child(datum(
                &label(&["versionCenter", "lastKnownGood"]),
                &inventory["lastKnownGoodVersion"],
                cx,
            ));
        let mut badges = vec![
            label(&["versionCenter", "channel"]).replace(
                "{value}",
                inventory["updateChannel"].as_str().unwrap_or_default(),
            ),
            label(&["versionCenter", "policy"]).replace(
                "{value}",
                inventory["updatePolicy"].as_str().unwrap_or_default(),
            ),
        ];
        if self.snapshot["catalog"]["stale"] == true {
            badges.push(label(&["versionCenter", "catalogStale"]));
        }
        if self.platform()["status"] == "disabled" {
            badges.push(label(&["versionCenter", "platformDisabled"]));
        }
        if self.version_error.is_some() {
            badges.push(label(&["versionCenter", "historyFallback"]));
        }
        v_flex()
            .gap_3()
            .border_b_1()
            .border_color(c.border)
            .pb_4()
            .child(header)
            .child(details)
            .child(self.version_actions(disabled, cx))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1p5()
                    .children(badges.into_iter().map(|text| {
                        div()
                            .text_xs()
                            .line_height(rems(1.))
                            .px_2()
                            .py_0p5()
                            .border_1()
                            .border_color(c.border)
                            .rounded_full()
                            .child(text)
                    })),
            )
    }
}
fn datum(label: &str, value: &Value, cx: &App) -> Div {
    v_flex()
        .gap_0p5()
        .child(
            form::status(label, false, cx)
                .text_xs()
                .line_height(rems(1.)),
        )
        .child(
            div()
                .text_xs()
                .line_height(rems(1.))
                .font_family(
                    gpui_kit::component::ActiveTheme::theme(cx)
                        .mono_font_family
                        .clone(),
                )
                .font_weight(FontWeight::MEDIUM)
                .child(
                    value
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or("-")
                        .to_owned(),
                ),
        )
}
