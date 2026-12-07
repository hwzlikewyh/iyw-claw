use super::*;
#[path="settings_memory_health.rs"]mod health;
use health::{storage,companion};
impl Panel {
    pub(super) fn diagnostics_view(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let head = gpui_kit::base::Button::new("expand-memory-diagnostics")
            .accessibility_label(label(&["diagnostics", "title"]))
            .w_full()
            .px_4()
            .py_3()
            .flex()
            .justify_start()
            .items_start()
            .gap_2()
            .child(
                Icon::from(IconName::Activity)
                    .size_4()
                    .text_color(c.muted_fg)
                    .mt_0p5(),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .w_full()
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label(&["diagnostics", "title"])),
                    )
                    .child(
                        form::status(&label(&["diagnostics", "description"]), false, cx)
                            .mt_0p5()
                            .text_xs()
                            .line_height(rems(1.25)),
                    ),
            )
            .on_click(cx.listener(|s, _, _, cx| {
                s.expanded = !s.expanded;
                cx.notify();
            }));
        let mut outer = v_flex()
            .rounded(rems(0.875))
            .border_1()
            .border_color(c.border)
            .bg(c.panel)
            .overflow_hidden()
            .child(head);
        if self.expanded {
            let Some(owner) = self.owner.upgrade() else {
                return outer;
            };
            let memory = owner.read(cx);
            let snapshot = &memory.snapshot;
            outer = outer.child(
                v_flex()
                    .px_4()
                    .py_3()
                    .gap_4()
                    .border_t_1()
                    .border_color(c.border)
                    .child(
                        div()
                            .grid()
                            .grid_cols(if memory.content_width >= 768. { 2 } else { 1 })
                            .gap_4()
                            .child(storage(snapshot, cx))
                            .child(companion(snapshot, cx)),
                    )
                    .child(self.harvest_view(memory.saving, cx)),
            );
        }
        outer
    }
    fn harvest_view(&self, parent_busy: bool, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let disabled = self.busy || parent_busy;
        let mut body = v_flex()
            .pt_3()
            .border_t_1()
            .border_color(c.border)
            .text_xs()
            .line_height(rems(1.))
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_2()
                    .mb_2()
                    .child(
                        h_flex()
                            .gap_1p5()
                            .font_weight(FontWeight::MEDIUM)
                            .child(
                                Icon::from(IconName::Layers)
                                    .size(px(14.))
                                    .text_color(c.muted_fg),
                            )
                            .child(label(&["diagnostics", "harvest"])),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("rescan-memory-harvest")
                                    .outline()
                                    .h_8()
                                    .px_3()
                                    .rounded(px(26.))
                                    .text_sm()
                                    .label(label(&["diagnostics", "rescan"]))
                                    .disabled(disabled)
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.operate(
                                            ("rescan_user_memory_harvest", json!({"execute":true})),
                                            false,
                                            cx,
                                        )
                                    })),
                            )
                            .child(
                                Button::new("rebuild-memory-candidate-index")
                                    .outline()
                                    .h_8()
                                    .px_3()
                                    .rounded(px(26.))
                                    .text_sm()
                                    .label(label(&["diagnostics", "rebuildIndex"]))
                                    .disabled(disabled)
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.operate(
                                            (
                                                "rebuild_user_memory_candidate_index",
                                                json!({"execute":true}),
                                            ),
                                            false,
                                            cx,
                                        )
                                    })),
                            ),
                    ),
            );
        if self.data.is_null() {
            return body.child(
                form::status(&label(&["diagnostics", "harvestNever"]), false, cx).text_xs(),
            );
        }
        let mut counts = h_flex().flex_wrap().gap_x_3().gap_y_1();
        for (key, caption) in [
            ("queued", "harvestQueued"),
            ("extracting", "harvestExtracting"),
            ("proposed", "harvestProposed"),
            ("noop", "harvestNoop"),
            ("failed", "harvestFailed"),
            ("dead", "harvestDead"),
            ("backlog", "harvestBacklog"),
        ] {
            counts = counts.child(format!(
                "{} {}",
                label(&["diagnostics", caption]),
                value(&self.data, key)
            ));
        }
        for (key, caption) in [
            ("discoveredUnqueued", "harvestDiscovered"),
            ("skippedSensitiveUnqueued", "harvestSensitiveSkipped"),
            ("skippedContextPoorUnqueued", "harvestContextPoorSkipped"),
        ] {
            if self.data[key].as_u64().unwrap_or(0) > 0 {
                counts = counts.child(format!(
                    "{} {}",
                    label(&["diagnostics", caption]),
                    value(&self.data, key)
                ));
            }
        }
        body = body.child(counts);
        let mut dates = h_flex()
            .mt_1()
            .flex_wrap()
            .gap_x_3()
            .gap_y_1()
            .text_color(c.muted_fg);
        for (key, caption) in [
            ("lastHarvestAt", "harvestLast"),
            ("lastSuccessWriteAt", "harvestLastSuccess"),
            ("lastFailureAt", "harvestLastFailure"),
        ] {
            if let Some(date) = self.data[key].as_str() {
                dates = dates.child(
                    div()
                        .when(key == "lastFailureAt", |v| v.text_color(rgb(0xf87171)))
                        .child(format!("{} {date}", label(&["diagnostics", caption]))),
                );
            }
        }
        if self.data["lastHarvestAt"].is_null() && self.data["lastFailureAt"].is_null() {
            dates = dates.child(label(&["diagnostics", "harvestNever"]));
        }
        body.child(dates)
    }
}
