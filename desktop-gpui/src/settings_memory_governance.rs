use super::*;
impl Panel {
    pub(super) fn governance_view(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let disabled = self.locked(cx);
        let head = h_flex()
            .items_start()
            .justify_between()
            .gap_3()
            .child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(
                        Icon::from(IconName::ShieldCheck)
                            .size_4()
                            .text_color(c.muted_fg),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .line_height(rems(1.25))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(label(&["governance", "title"])),
                            )
                            .child(
                                form::status(&label(&["governance", "description"]), false, cx)
                                    .text_xs()
                                    .line_height(rems(1.25)),
                            ),
                    ),
            )
            .child(self.refresh_button("governance", cx).disabled(disabled));
        let mut body = section(cx).child(head);
        let Some(items) = self.data["recommendations"].as_array() else {
            return body;
        };
        if items.is_empty() {
            return body.child(form::status(&label(&["governance", "empty"]), false, cx).text_xs());
        }
        body = body.child(
            form::status(
                &format!(
                    "{}: {}",
                    label(&["governance", "retained"]),
                    value(&self.data, "retainedCount")
                ),
                false,
                cx,
            )
            .text_xs(),
        );
        let mut list = v_flex().border_y_1().border_color(c.border);
        for (index, item) in items.iter().enumerate() {
            let id = item["id"].as_str().unwrap_or_default().to_owned();
            let selected = self.selected.contains(&id);
            list = list.child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .py_3()
                    .border_b_1()
                    .border_color(c.border)
                    .child(
                        Checkbox::new(("govern-memory-item", index))
                            .checked(selected)
                            .disabled(disabled)
                            .on_click(cx.listener(move |s, checked: &bool, _, cx| {
                                if *checked {
                                    s.selected.insert(id.clone());
                                } else {
                                    s.selected.remove(&id);
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .line_height(rems(1.25))
                                    .child(value(item, "content")),
                            )
                            .child(
                                form::status(
                                    &label(&[
                                        "governance",
                                        item["reason"].as_str().unwrap_or_default(),
                                    ]),
                                    false,
                                    cx,
                                )
                                .mt_1()
                                .text_xs(),
                            ),
                    ),
            );
        }
        body.child(list).child(Checkbox::new("acknowledge-memory-governance").label(label(&["governance","acknowledge"])).checked(self.acknowledged)
            .disabled(disabled || self.selected.is_empty()).on_click(cx.listener(|s,value:&bool,_,cx|{s.acknowledged=*value;cx.notify();})))
            .child(Button::new("apply-memory-governance").primary().h_8().px_3().rounded(px(26.)).text_sm().icon(IconName::Check).label(label(&["governance","apply"]))
                .disabled(disabled || !self.acknowledged || self.selected.is_empty()).on_click(cx.listener(|s,_,_,cx|{
                    s.operate(("apply_memory_governance",json!({"request":{"expectedRevision":s.data["revision"],"ids":s.selected,"acknowledged":s.acknowledged}})),true,cx);
                })))
    }
}
