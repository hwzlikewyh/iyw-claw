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
            let disabled = self.saving || self.editing_entry(cx) || (key != "enabled" && self.flags["enabled"] != true);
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
            rows.child(self.access_view(cx)),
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
                    .disabled(self.saving || self.editing_entry(cx))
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
        if self.refresh && !self.loading && !self.editing_entry(cx) {
            self.load(w, cx);
        }
        if self.account.status["locked"] == true {
            return v_flex().size_full().p_5().items_center().justify_center()
                .child(self.cloud_summary(cx).max_w(rems(32.))).into_any_element();
        }
        if self.loading || !self.account.ready {
            return h_flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(form::status(&label(&["loading"]), false, cx))
                .into_any_element();
        }
        if self.snapshot.is_null() {
            return v_flex()
                .id("memory-reconciliation-fallback")
                .size_full().overflow_y_scroll()
                .p_4()
                .gap_3()
                .items_center()
                .when(self.error.is_some(), |v| v.child(self.cloud_summary(cx)))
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
                .children(self.panels.get(&Kind::Reconciliation).cloned()
                    .map(|panel| div().w_full().max_w(rems(48.)).child(panel)))
                .into_any_element();
        }
        let mut body = v_flex().gap_5()
            .child(self.cloud_summary(cx))
            .children(self.health_detail().map(|e| form::status(&e,true,cx)))
            .when_some(self.snapshot["staleRunningSessions"].as_u64().filter(|n|*n>0),|v,n|{
                v.child(form::status(&format!("{n} 个运行中的会话仍使用原记忆设置，新对话将应用最新设置。"),false,cx))
            })
            .children(self.error.as_ref().map(|e| form::status(e,true,cx)));
        {
            if !self.account.status.is_null(){body=body.child(self.recent_work(cx));}
            body=body
                .children(self.panels.get(&Kind::Effectiveness).cloned())
                .child(self.documents_view(cx))
                .child(self.policy_view(cx))
                .child(cloud_view::disclosure(
                    ("advanced-memory", IconName::Stethoscope.into(), label(&["overview", "advanced"])),
                    self.account.advanced,
                    cx,
                )
                    .on_click(cx.listener(|s,_,w,cx|{
                        s.account.advanced=!s.account.advanced;
                        if s.account.advanced {s.create_panels(w,cx);}
                        cx.notify()
                    })));
            if self.account.advanced {
                body=body.children(Kind::ALL.into_iter().filter(|k| *k!=Kind::Effectiveness)
                    .filter_map(|k|self.panels.get(&k).cloned()));
            }
        }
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
