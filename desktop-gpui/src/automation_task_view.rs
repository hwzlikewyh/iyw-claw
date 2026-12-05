use super::*;

impl Automations {
    pub(super) fn task_actions(&self, task: &Value, cx: &Context<Self>) -> Div {
        use gpui_kit::{assets::IconName, component::Icon};
        let c = Colors::get(cx);
        let task_id = id(task);
        let editing = task.clone();
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(self.task_switch(task, cx))
            .child(
                self.button("edit-automation", "编辑", cx)
                    .border_1()
                    .border_color(c.border)
                    .flex_row_reverse()
                    .gap_1()
                    .child(Icon::from(IconName::Pencil).size(px(14.)))
                    .on_click(cx.listener(move |s, _, w, cx| s.edit(Some(editing.clone()), w, cx))),
            )
            .child(
                self.button("run-automation", "立即运行", cx)
                    .bg(c.primary)
                    .text_color(white())
                    .flex_row_reverse()
                    .gap_1()
                    .child(Icon::from(IconName::Play).size(px(14.)))
                    .disabled(self.busy || task["last_run_status"] == "running")
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.perform("automation_run_now", json!({"automationId":task_id}), cx)
                    })),
            )
            .child(self.delete_task_button(task, cx))
    }
    fn delete_task_button(&self, task: &Value, cx: &Context<Self>) -> gpui_kit::base::Button {
        let task_id = id(task);
        let name = s(task, "name").to_owned();
        let c = Colors::get(cx);
        gpui_kit::base::Button::new("delete-automation")
            .accessibility_label("删除")
            .size(px(28.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .disabled(self.busy)
            .hover(move |v| v.bg(c.muted))
            .child(gpui_kit::component::Icon::from(gpui_kit::assets::IconName::Trash).size(px(14.)))
            .on_click(cx.listener(move |s, _, w, cx| {
                s.confirm(
                    (
                        "automation_delete",
                        json!({"id":task_id}),
                        format!("删除自动化「{name}」？此操作不可撤销。"),
                    ),
                    w,
                    cx,
                )
            }))
    }

    pub(super) fn task_summary(&self, task: &Value, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let next = if task["enabled"] == true {
            records::date(&task["next_run_at"])
        } else {
            "已暂停".into()
        };
        let mut info = h_flex()
            .flex_wrap()
            .gap_4()
            .text_xs()
            .text_color(c.muted_fg)
            .child(text(records::schedule(s(task, "cron"))))
            .child(text(s(task, "timezone").to_owned()))
            .child(text(self.folder_name(task)))
            .child(text(
                crate::session_manager::builtin_name(s(task, "agent_type")).unwrap_or("智能体"),
            ))
            .child(text(format!("下次运行 · {next}")));
        if let Some(labels) = task["config"]["label_snapshot"]["config_labels"].as_object() {
            for value in labels.values().filter_map(Value::as_str) {
                info = info.child(
                    div()
                        .px_2()
                        .border_1()
                        .border_color(c.border)
                        .rounded(px(4.))
                        .child(text(value.to_owned())),
                );
            }
        }
        v_flex()
            .gap_4()
            .p(px(22.))
            .rounded(px(12.))
            .border_1()
            .border_color(c.border)
            .bg(c.background)
            .child(
                div()
                    .text_xs()
                    .line_height(relative(1.8))
                    .child(text(s(&task["config"], "display_text").to_owned())),
            )
            .child(info)
    }
}
