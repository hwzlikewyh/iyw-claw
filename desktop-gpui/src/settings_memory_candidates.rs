use super::*;
impl Panel {
    pub(super) fn candidates_view(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut candidates: Vec<_> = self.data["candidates"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        candidates.sort_by(|a, b| value(b, "lastObservedAt").cmp(&value(a, "lastObservedAt")));
        let title = h_flex()
            .items_start()
            .gap_2()
            .child(Icon::from(IconName::Bot).size_4().text_color(c.muted_fg))
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label(&["diagnostics", "candidates", "title"])),
                    )
                    .child(
                        form::status(
                            &label(&["diagnostics", "candidates", "activityDescription"]),
                            false,
                            cx,
                        )
                        .mt_0p5()
                        .text_xs()
                        .line_height(rems(1.25)),
                    ),
            );
        let head = h_flex()
            .px_4()
            .py_3()
            .justify_between()
            .items_start()
            .gap_3()
            .border_b_1()
            .border_color(c.border)
            .child(title)
            .child(
                div()
                    .border_1()
                    .border_color(c.border)
                    .rounded_full()
                    .px_2()
                    .text_size(rems(0.625))
                    .line_height(rems(1.))
                    .child(format!(
                        "{} {}",
                        candidates.len(),
                        label(&["diagnostics", "candidates", "totalLabel"])
                    )),
            );
        let mut rows = v_flex();
        for (index, candidate) in candidates.iter().enumerate() {
            rows = rows.child(self.candidate_row((index, candidate), cx));
        }
        if candidates.is_empty() {
            rows = rows.child(
                form::status(&label(&["diagnostics", "candidates", "empty"]), false, cx)
                    .px_4()
                    .py_5()
                    .text_xs(),
            );
        }
        v_flex()
            .rounded(rems(0.875))
            .border_1()
            .border_color(c.border)
            .bg(c.panel)
            .overflow_hidden()
            .child(head)
            .child(
                div()
                    .id("memory-candidates-scroll")
                    .max_h(rems(20.))
                    .overflow_y_scroll()
                    .child(rows),
            )
    }
    fn candidate_row(&self, (index, candidate): (usize, &Value), cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let state = candidate["status"].as_str().unwrap_or_default();
        let active = matches!(state, "tentative" | "emerging" | "pending_confirmation");
        let icon = if state == "confirmed" {
            IconName::Check
        } else if active {
            IconName::CircleDot
        } else {
            IconName::SkipForward
        };
        let tone = if state == "confirmed" {
            rgb(0x10b981).into()
        } else if active {
            rgb(0xf59e0b).into()
        } else {
            c.muted_fg
        };
        let sources = candidate["sourceAgents"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|agent| crate::session_manager::builtin_name(agent).unwrap_or(agent))
            .collect::<Vec<_>>()
            .join(" · ");
        let mut body = v_flex()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(c.border)
            .child(
                h_flex()
                    .flex_wrap()
                    .items_start()
                    .gap_3()
                    .justify_between()
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_sm()
                                    .line_height(rems(1.25))
                                    .child(value(candidate, "content")),
                            )
                            .child(
                                form::status(
                                    &format!(
                                        "{} · {} {} · {} {}%{}",
                                        value(candidate, "signal"),
                                        value(candidate, "observationCount"),
                                        label(&["diagnostics", "candidates", "observationsLabel"]),
                                        label(&["diagnostics", "candidates", "confidenceLabel"]),
                                        value(candidate, "confidence"),
                                        if sources.is_empty() {
                                            String::new()
                                        } else {
                                            format!(" · {sources}")
                                        }
                                    ),
                                    false,
                                    cx,
                                )
                                .mt_1()
                                .text_size(rems(0.6875))
                                .line_height(rems(1.25)),
                            )
                            .child(
                                form::status(&value(candidate, "lastObservedAt"), false, cx)
                                    .text_size(rems(0.6875))
                                    .line_height(rems(1.5)),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .text_size(rems(0.6875))
                            .line_height(rems(1.5))
                            .text_color(tone)
                            .child(Icon::from(icon).size_3())
                            .child(label(&["diagnostics", "candidates", state])),
                    ),
            );
        if active && !self.data["revision"].is_null() {
            let id = candidate["id"].clone();
            let reject = id.clone();
            body=body.child(h_flex().mt_2().gap_1().child(Button::new(("confirm-memory-candidate",index)).ghost().size_9().rounded(px(26.)).icon(IconName::Check)
                .accessibility_label(label(&["entries","confirmCandidate"]))
                .tooltip(label(&["entries","confirmCandidate"])).disabled(self.busy).on_click(cx.listener(move|s,_,_,cx|{
                    s.operate(("resolve_user_memory_candidate",json!({"request":{"candidateId":id,"expectedRevision":s.data["revision"],"resolution":{"type":"confirm","editedContent":null}}})),true,cx);
                })))
                .child(Button::new(("reject-memory-candidate",index)).ghost().size_9().rounded(px(26.)).icon(IconName::X).accessibility_label(label(&["entries","rejectCandidate"]))
                .tooltip(label(&["entries","rejectCandidate"])).disabled(self.busy)
                    .on_click(cx.listener(move|s,_,_,cx|s.operate(("resolve_user_memory_candidate",json!({"request":{"candidateId":reject,"expectedRevision":s.data["revision"],"resolution":{"type":"reject"}}})),true,cx)))));
        }
        body
    }
}
