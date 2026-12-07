use super::*;
use panels::Kind;
impl Memory {
    fn policy_view(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut rows = v_flex();
        for (index, (key, hint)) in [
            ("enabled", "enabledDescription"),
            ("agentWriteEnabled", "agentWriteDescription"),
            ("inheritToSubagents", "inheritDescription"),
        ]
        .into_iter()
        .enumerate()
        {
            let disabled = self.saving || (key != "enabled" && self.flags["enabled"] != true);
            let toggle = Switch::new(key)
                .checked(self.flags[key] == true)
                .accessibility_label(label(&["policy", key]))
                .disabled(disabled)
                .on_click(cx.listener(move |s, value: &bool, _, cx| {
                    s.flags[key] = (*value).into();
                    cx.notify();
                }));
            rows = rows.child(
                form::row(
                    &label(&["policy", key]),
                    &label(&["policy", hint]),
                    toggle,
                    cx,
                )
                .when(index > 0, |v| {
                    v.border_t_1().border_color(c.border.opacity(0.6))
                }),
            );
        }
        form::section_icon(
            (
                &label(&["policy", "title"]),
                &label(&["policy", "description"]),
                Some(IconName::Settings2),
            ),
            rows,
            cx,
        )
    }
    fn header_actions(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let (status, error) = self.health();
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                div()
                    .px_2()
                    .py_0p5()
                    .rounded_full()
                    .border_1()
                    .border_color(if error { c.danger() } else { c.border })
                    .text_xs()
                    .line_height(rems(1.))
                    .text_color(if error { c.danger() } else { c.foreground })
                    .child(status),
            )
            .child(
                Button::new("reload-user-memory")
                    .outline()
                    .h_8()
                    .px_3()
                    .rounded(px(26.))
                    .text_sm()
                    .icon(IconName::RefreshCw)
                    .label(label(&["reload"]))
                    .disabled(self.saving)
                    .on_click(cx.listener(|s, _, w, cx| s.reload(w, cx))),
            )
            .child(
                Button::new("save-user-memory")
                    .primary()
                    .h_8()
                    .px_3()
                    .rounded(px(26.))
                    .text_sm()
                    .icon(IconName::Save)
                    .label(label(&[if self.saving { "saving" } else { "save" }]))
                    .disabled(self.saving || !self.dirty(cx))
                    .on_click(cx.listener(|s, _, w, cx| s.save(w, cx))),
            )
    }
    fn health(&self) -> (String, bool) {
        let snapshot = &self.snapshot;
        let key = if snapshot["availability"].is_object()
            && snapshot["availability"]["available"] == false
        {
            "unavailable"
        } else if snapshot["companionHealth"].is_object()
            && snapshot["companionHealth"]["status"] != "ready"
        {
            "companionUnavailable"
        } else if snapshot["candidateDiagnostic"].is_object()
            && snapshot["candidateDiagnostic"]["available"] == false
        {
            "candidateUnavailable"
        } else if snapshot["enabled"] == true {
            "active"
        } else {
            "disabled"
        };
        (
            label(&["status", key]),
            !matches!(key, "active" | "disabled"),
        )
    }
    fn health_detail(&self) -> Option<String> {
        for (key, field, good) in [
            ("availability", "available", json!(true)),
            ("companionHealth", "status", json!("ready")),
            ("candidateDiagnostic", "available", json!(true)),
        ] {
            if self.snapshot[key].is_object() && self.snapshot[key][field] != good {
                return Some(
                    self.snapshot[key]["detail"]
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| label(&["status", "unavailable"])),
                );
            }
        }
        None
    }
}
impl Render for Memory {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = f32::from(w.viewport_size().width);
        self.content_width = width - if width >= 768. { 248. } else { 40. };
        if self.refresh && !self.loading {
            self.load(w, cx);
        }
        if self.loading {
            return h_flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(form::status(&label(&["loading"]), false, cx))
                .into_any_element();
        }
        if self.snapshot.is_null() {
            return v_flex()
                .size_full()
                .p_4()
                .gap_3()
                .items_center()
                .justify_center()
                .children(self.error.as_ref().map(|e| form::status(e, true, cx)))
                .child(
                    Button::new("reload-unavailable-memory")
                        .outline()
                        .h_8()
                        .px_3()
                        .rounded(px(26.))
                        .label(label(&["reload"]))
                        .on_click(cx.listener(|s, _, w, cx| s.load(w, cx))),
                )
                .children(self.panels.get(&Kind::Reconciliation).cloned())
                .into_any_element();
        }
        let mut body = v_flex()
            .gap_5()
            .children(self.health_detail().map(|e| form::status(&e, true, cx)))
            .children(self.error.as_ref().map(|e| form::status(e, true, cx)))
            .child(self.policy_view(cx));
        body = body.child(
            v_flex().gap_3().children(
                [Kind::Candidates, Kind::Diagnostics]
                    .into_iter()
                    .filter_map(|kind| self.panels.get(&kind).cloned()),
            ),
        );
        for kind in [
            Kind::Semantic,
            Kind::Authority,
            Kind::Learning,
            Kind::Reconciliation,
            Kind::Governance,
            Kind::Effectiveness,
            Kind::Maintenance,
        ] {
            if let Some(panel) = self.panels.get(&kind) {
                body = body.child(panel.clone());
            }
        }
        body = body.child(self.documents_view(cx));
        form::page_with_action(
            "native-user-memory",
            (
                &label(&["title"]),
                &label(&["description"]),
                IconName::Brain,
            ),
            Some(self.header_actions(cx).into_any_element()),
            body,
            cx,
        )
    }
}
