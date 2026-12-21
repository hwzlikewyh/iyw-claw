use super::*;
impl Automations {
    pub(super) fn card_footer(&self, task: &Value, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let (status, color) = match s(task, "last_run_status") {
            "succeeded" => ("成功", rgb(0x059669)),
            "failed" => ("失败", rgb(0xdc2626)),
            "running" => ("运行中", c.primary.into()),
            "cancelled" => ("已取消", c.muted_fg.into()),
            _ => ("尚未运行", c.muted_fg.into()),
        };
        h_flex()
            .min_h(px(55.))
            .py(px(10.))
            .border_t_1()
            .border_color(c.border)
            .gap(px(6.))
            .child(
                h_flex()
                    .gap(px(6.))
                    .text_size(px(11.))
                    .text_color(color)
                    .child(
                        Icon::from(if status == "成功" {
                            IconName::Check
                        } else {
                            IconName::Pause
                        })
                        .size(px(12.)),
                    )
                    .child(text(status)),
            )
            .child(div().text_size(px(9.)).text_color(c.muted_fg).child(text(
                if task["last_run_at"].is_null() {
                    String::new()
                } else {
                    records::date(&task["last_run_at"])
                },
            )))
            .child(div().flex_1())
            .child(self.card_actions(task, cx))
    }
    fn card_actions(&self, task: &Value, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let task_id = id(task);
        let editing = task.clone();
        h_flex()
            .gap(px(2.))
            .child(
                self.card_icon("run-automation", "立即运行", IconName::Play, cx)
                    .disabled(self.busy || task["last_run_status"] == "running")
                    .on_click(cx.listener(move |s, _, _, cx| {
                        cx.stop_propagation();
                        s.perform("automation_run_now", json!({"automationId":task_id}), cx);
                    })),
            )
            .child(
                self.card_icon("edit-automation", "编辑", IconName::Pencil, cx)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.edit(Some(editing.clone()), w, cx);
                    })),
            )
            .child(
                self.button("automation-records", "记录", cx)
                    .px(px(6.))
                    .text_size(px(11.))
                    .text_color(c.primary)
                    .gap_1()
                    .child(Icon::from(IconName::ArrowRight).size(px(12.)))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.change_screen(Screen::Detail(task_id), w, cx);
                    })),
            )
    }
    fn card_icon(
        &self,
        key: &'static str,
        label: &'static str,
        icon: IconName,
        cx: &Context<Self>,
    ) -> Button {
        let c = Colors::get(cx);
        Button::new(key)
            .accessibility_label(label)
            .tooltip(move|w,cx|gpui_kit::component::tooltip::Tooltip::new(label).build(w,cx))
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_color(c.foreground)
            .disabled(self.busy)
            .hover(move |v| v.bg(c.muted))
            .child(Icon::from(icon).size(px(14.)))
    }
}
