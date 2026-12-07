use super::*;
use gpui_kit::component::radio::Radio;
#[path = "settings_memory_conflict.rs"]
mod conflict;
impl Panel {
    pub(super) fn reconciliation_view(&self, _: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut body = section(cx).child(heading(
            &label(&["reconcile", "title"]),
            None,
            self.refresh_button("reconcile", cx),
            cx,
        ));
        if self.data.is_null() {
            return body
                .child(form::status(&label(&["reconcile", "loading"]), false, cx).text_xs());
        }
        body = body.child(
            form::status(
                &label(&["reconcile", self.data["mode"].as_str().unwrap_or("healthy")]),
                false,
                cx,
            )
            .text_xs(),
        );
        for (index, file) in self.data["files"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let file = file.clone();
            let api = self.api.clone();
            let revision = self.data["revision"].clone();
            let owner = cx.weak_entity();
            body = body.child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .border_b_1()
                    .border_color(c.border)
                    .py_2()
                    .child(div().min_w_0().text_xs().child(value(&file, "name")))
                    .child(
                        Button::new(("compare-memory-file", index))
                            .outline()
                            .h_8()
                            .px_3()
                            .rounded(px(26.))
                            .text_sm()
                            .icon(IconName::FileDiff)
                            .label(label(&["reconcile", "compare"]))
                            .disabled(self.busy)
                            .on_click(move |_, w, cx| {
                                conflict::Conflict::open(
                                    (api.clone(), owner.clone()),
                                    (file.clone(), revision.clone()),
                                    w,
                                    cx,
                                )
                            }),
                    ),
            );
        }
        if self.data["mode"] == "restore_required" {
            body = body.child(self.recovery_view(cx));
        }
        body
    }
    fn recovery_view(&self, cx: &Context<Self>) -> Div {
        let mut body = v_flex().gap_3().child(
            form::status(
                &format!(
                    "{}: {} · {}: {}",
                    label(&["reconcile", "databaseEpoch"]),
                    value(&self.data, "databaseEpoch"),
                    label(&["reconcile", "requiredEpoch"]),
                    value(&self.data, "requiredEpoch")
                ),
                false,
                cx,
            )
            .text_xs(),
        );
        let sources = self.data["recoverySources"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        if sources.is_empty() {
            return body.child(
                form::status(&label(&["reconcile", "noEvidence"]), false, cx)
                    .text_xs()
                    .text_color(rgb(0xb45309)),
            );
        }
        body = body.child(
            div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(label(&["reconcile", "sources"])),
        );
        for (index, source) in sources.iter().enumerate() {
            let id = value(source, "id");
            let selected = self.source == id;
            let text = format!(
                "{} · v{}\n{}: {} · {}: {}",
                value(source, "label"),
                value(source, "epoch"),
                label(&["reconcile", "records"]),
                value(source, "records"),
                label(&["reconcile", "revisions"]),
                value(source, "revisions")
            );
            body = body.child(
                Radio::new(("memory-recovery-source", index))
                    .label(text)
                    .checked(selected)
                    .disabled(self.busy)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.source = id.clone();
                        s.acknowledged = false;
                        cx.notify();
                    })),
            );
        }
        body.child(Checkbox::new("acknowledge-memory-recovery").label(label(&["reconcile","acknowledge"])).checked(self.acknowledged)
                .disabled(self.busy || self.source.is_empty()).on_click(cx.listener(|s,value:&bool,_,cx|{s.acknowledged=*value;cx.notify();})))
            .child(Button::new("restore-memory-authority").primary().h_8().px_3().rounded(px(26.)).text_sm().icon(IconName::RotateCcw).label(label(&["reconcile","restore"]))
                .disabled(self.busy || self.source.is_empty() || !self.acknowledged).on_click(cx.listener(|s,_,_,cx|s.operate(("restore_user_memory_authority",json!({"request":{"expectedRevision":s.data["revision"],"sourceId":s.source}})),true,cx))))
    }
}
