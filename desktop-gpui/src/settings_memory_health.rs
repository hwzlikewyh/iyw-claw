use super::*;
pub(super) fn storage(snapshot: &Value, cx: &App) -> Div {
    let c = Colors::get(cx);
    let mut body = v_flex()
        .min_w_0()
        .text_xs()
        .line_height(rems(1.))
        .child(
            h_flex()
                .mb_1()
                .gap_1p5()
                .font_weight(FontWeight::MEDIUM)
                .child(
                    Icon::from(IconName::Database)
                        .size(px(14.))
                        .text_color(c.muted_fg),
                )
                .child(label(&["diagnostics", "root"])),
        )
        .child(
            div()
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(rems(0.6875))
                .line_height(rems(1.25))
                .child(value(snapshot, "resolvedRoot")),
        )
        .child(
            form::status(
                &format!(
                    "{}: {}",
                    label(&["diagnostics", "rootSource"]),
                    value(snapshot, "rootSource")
                ),
                false,
                cx,
            )
            .mt_1()
            .text_size(rems(0.6875)),
        );
    for (key, caption) in [
        ("availability", "availability"),
        ("candidateDiagnostic", "candidateState"),
    ] {
        let diagnostic = &snapshot[key];
        let available = diagnostic["available"] == true;
        let detail = if available {
            String::new()
        } else {
            diagnostic["detail"]
                .as_str()
                .map(|s| format!(" — {s}"))
                .unwrap_or_default()
        };
        body = body.child(div().mt_1().child(format!(
            "{}: {}{detail}",
            label(&["diagnostics", caption]),
            label(&[
                "diagnostics",
                if available {
                    "available"
                } else {
                    "unavailable"
                }
            ])
        )));
    }
    if !snapshot["recallIndexStatus"].is_null() {
        let index = &snapshot["recallIndexStatus"];
        let generation = index["indexGeneration"]
            .as_u64()
            .map(|n| format!(" · #{n}"))
            .unwrap_or_default();
        let error = index["lastError"]
            .as_str()
            .map(|s| format!(" — {s}"))
            .unwrap_or_default();
        body = body.child(div().mt_1().child(format!(
            "{}: {}{generation}{error}",
            label(&["diagnostics", "recallIndex"]),
            value(index, "status")
        )));
    }
    if !snapshot["migrationReport"].is_null() {
        let count = snapshot["migrationReport"]["warnings"]
            .as_array()
            .map_or(0, Vec::len);
        body = body.child(
            div()
                .mt_1()
                .when(count > 0, |v| v.text_color(rgb(0xf59e0b)))
                .child(
                    label(&[
                        "diagnostics",
                        if count > 0 {
                            "migrationWarnings"
                        } else {
                            "noWarnings"
                        },
                    ])
                    .replace("{count}", &count.to_string()),
                ),
        );
    }
    body
}
pub(super) fn companion(snapshot: &Value, cx: &App) -> Div {
    let health = &snapshot["companionHealth"];
    let ready = health["status"] == "ready";
    let version = label(&[
        "diagnostics",
        if health["detectedVersion"].is_string() {
            "companionVersion"
        } else {
            "companionNoVersion"
        },
    ])
    .replace("{expected}", &value(health, "expectedVersion"))
    .replace("{detected}", &value(health, "detectedVersion"));
    let mut body = v_flex()
        .min_w_0()
        .text_xs()
        .line_height(rems(1.))
        .child(
            h_flex()
                .mb_1()
                .gap_1p5()
                .font_weight(FontWeight::MEDIUM)
                .child(
                    Icon::from(IconName::HeartPulse)
                        .size(px(14.))
                        .text_color(Colors::get(cx).muted_fg),
                )
                .child(label(&["diagnostics", "companion"])),
        )
        .child(format!(
            "{}{}",
            if ready {
                label(&["diagnostics", "companionReady"])
            } else {
                value(health, "status")
            },
            if !ready {
                health["detail"]
                    .as_str()
                    .map(|s| format!(" — {s}"))
                    .unwrap_or_default()
            } else {
                String::new()
            }
        ))
        .child(div().mt_1().child(version))
        .child(
            div().mt_1().child(
                label(&["diagnostics", "companionTools"]).replace(
                    "{count}",
                    &health["advertisedTools"]
                        .as_array()
                        .map_or(0, Vec::len)
                        .to_string(),
                ),
            ),
        );
    let capabilities = &snapshot["projectedCapabilities"]["codex"];
    if !capabilities.is_null() {
        let names: Vec<_> = [
            ("readContext", "capabilityRead"),
            ("readDocuments", "capabilityReadDocuments"),
            ("confirmedAppend", "capabilityAppend"),
            ("candidateProposal", "capabilityPropose"),
        ]
        .into_iter()
        .filter(|(key, _)| capabilities[*key]["available"] == true)
        .map(|(_, caption)| label(&["diagnostics", caption]))
        .collect();
        body = body.child(div().mt_1().child(format!(
            "{}: {}",
            label(&["diagnostics", "capabilities"]),
            if names.is_empty() {
                label(&["diagnostics", "capabilityNo"])
            } else {
                names.join(" · ")
            }
        )));
    }
    body
}
