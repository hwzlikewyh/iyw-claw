use super::*;
#[path = "automation_card_footer.rs"]
mod footer;
use gpui_kit::{
    assets::IconName,
    base::{Button, Switch},
    component::Icon,
};

impl Automations {
    pub(super) fn task_card(&self, task: &Value, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let task_id = id(task);
        Button::new(("automation-card", task_id as usize))
            .accessibility_label(s(task, "name").to_owned())
            .flex()
            .flex_col()
            .items_stretch()
            .justify_start()
            .w_full()
            .min_w_0()
            .pt(px(21.))
            .px(px(21.))
            .pb_0()
            .bg(c.background)
            .border_1()
            .border_color(c.border)
            .rounded(px(13.))
            .shadow(vec![
                BoxShadow::new(px(0.), px(2.), black().opacity(0.02)).blur_radius(px(5.))
            ])
            .hover(move |v| v.border_color(c.border.blend(c.primary.opacity(0.35))))
            .on_click(
                cx.listener(move |s, _, w, cx| s.change_screen(Screen::Detail(task_id), w, cx)),
            )
            .child(self.card_heading(task, cx))
            .child(self.card_description(task, cx))
            .child(self.card_schedule(task, cx))
            .child(self.card_notification(task, cx))
            .child(self.card_footer(task, cx))
    }
    fn card_description(&self, task: &Value, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        v_flex()
            .child(
                div()
                    .mt(px(18.))
                    .h(px(46.))
                    .overflow_hidden()
                    .line_clamp(2)
                    .text_size(px(12.))
                    .line_height(px(22.8))
                    .text_color(c.muted_fg)
                    .child(text(
                        task["config"]["display_text"]
                            .as_str()
                            .unwrap_or("—")
                            .to_owned(),
                    )),
            )
            .child(
                h_flex()
                    .mt(px(12.))
                    .h(px(24.))
                    .gap(px(6.))
                    .text_size(px(10.))
                    .text_color(c.muted_fg)
                    .child(Icon::from(IconName::Folder).size(px(12.)).flex_shrink_0())
                    .child(div().truncate().child(text(self.folder_name(task)))),
            )
    }
    fn card_heading(&self, task: &Value, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let enabled = task["enabled"] == true;
        let agent = task["config"]["label_snapshot"]["agent_label"]
            .as_str()
            .or_else(|| crate::session_manager::builtin_name(s(task, "agent_type")))
            .unwrap_or("智能体");
        let icon = h_flex()
            .size(px(40.))
            .flex_shrink_0()
            .justify_center()
            .rounded(px(11.))
            .border_1()
            .border_color(c.border.blend(c.primary.opacity(0.12)))
            .bg(c.primary.opacity(0.05))
            .when(task["config"]["bot_target"].is_object(), |v| {
                let index = task["config"]["label_snapshot"]["bot_avatar"].as_u64().map(|n|n as usize);
                v.child(crate::bot_groups::avatar::badge(index,false,cx))
            })
            .when(!task["config"]["bot_target"].is_object(), |v| {
                v.children(crate::agent_glyph::image(s(task, "agent_type")).map(|im|gpui_kit::img(im).size(px(20.))))
            })
            .when(!enabled, |v| v.opacity(0.65));
        h_flex()
            .h(px(50.))
            .gap(px(11.))
            .child(icon)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(px(24.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(text(s(task, "name").to_owned())),
                    )
                    .child(
                        div()
                            .mt(px(2.))
                            .text_size(px(11.))
                            .line_height(px(24.))
                            .text_color(c.muted_fg)
                            .child(text(agent.to_owned())),
                    ),
            )
            .child(self.task_switch(task, cx))
    }
    pub(super) fn task_switch(&self, task: &Value, cx: &Context<Self>) -> Switch {
        let c = Colors::get(cx);
        let enabled = task["enabled"] == true;
        let task_id = id(task);
        let owner = cx.weak_entity();
        Switch::new(("automation-enabled", task_id as usize))
            .accessibility_label(if enabled {
                "停用自动化"
            } else {
                "启用自动化"
            })
            .checked(enabled)
            .disabled(self.busy)
            .flex()
            .items_center()
            .w(px(36.))
            .h(px(20.))
            .rounded_full()
            .border_1()
            .border_color(transparent_black())
            .bg(if enabled {
                c.primary
            } else {
                c.muted_fg.opacity(0.3)
            })
            .child(
                div()
                    .ml(px(if enabled { 16. } else { 2. }))
                    .size(px(16.))
                    .rounded_full()
                    .bg(c.background)
                    .shadow_sm(),
            )
            .on_change(move |next, _, _, cx| {
                cx.stop_propagation();
                let _ = owner.update(cx, |s, cx| {
                    s.perform(
                        "automation_set_enabled",
                        json!({"id":task_id,"enabled":next}),
                        cx,
                    )
                });
            })
    }
    fn schedule_next(&self, task: &Value, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let enabled = task["enabled"] == true;
        let next = if enabled {
            records::date(&task["next_run_at"])
        } else {
            "已暂停".into()
        };
        v_flex()
            .items_end()
            .flex_shrink_0()
            .child(
                div()
                    .text_size(px(9.))
                    .line_height(px(24.))
                    .text_color(c.muted_fg)
                    .child(text("下次运行")),
            )
            .child(
                div()
                    .text_size(px(10.))
                    .line_height(px(24.))
                    .child(text(next)),
            )
    }
    fn card_schedule(&self, task: &Value, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let enabled = task["enabled"] == true;
        let description = records::schedule(s(task, "cron"));
        let (label, clock) = description.rsplit_once(' ').unwrap_or((&description, ""));
        h_flex()
            .mt(px(18.))
            .h(px(80.))
            .px(px(13.))
            .py(px(14.))
            .justify_between()
            .gap_3()
            .rounded(px(8.))
            .border_1()
            .border_color(c.border.blend(c.primary.opacity(0.08)))
            .bg(if enabled {
                c.primary.opacity(0.04)
            } else {
                c.muted
            })
            .text_color(if enabled {
                c.foreground.blend(c.primary.opacity(0.45))
            } else {
                c.muted_fg
            })
            .child(
                h_flex()
                    .gap_2()
                    .min_w_0()
                    .child(Icon::from(IconName::Clock).size(px(14.)).opacity(0.6))
                    .child(div().text_size(px(13.)).child(text(label.to_owned())))
                    .child(
                        div()
                            .text_size(px(22.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(text(clock.to_owned())),
                    ),
            )
            .child(self.schedule_next(task, cx))
    }
    pub(super) fn card_notification(&self, task: &Value, cx: &Context<Self>) -> Button {
        let c = Colors::get(cx);
        let channel = task["config"]["notification_channel_id"].as_i64();
        let label = channel
            .map(|id| {
                self.channels
                    .iter()
                    .find(|v| v["id"] == id)
                    .map(|v| s(v, "name"))
                    .unwrap_or("渠道不可用")
            })
            .unwrap_or("选择对话渠道")
            .to_owned();
        let task = task.clone();
        Button::new("automation-notification")
            .accessibility_label("任务完成通知")
            .flex()
            .items_center()
            .w_full()
            .h(px(56.))
            .gap(px(7.))
            .text_size(px(10.))
            .text_color(c.muted_fg)
            .hover(move |v| v.text_color(c.primary))
            .child(Icon::from(IconName::MessageCircle).size(px(14.)))
            .child(text("完成通知"))
            .child(div().flex_1())
            .child(div().truncate().child(text(label)))
            .child(Icon::from(IconName::ChevronRight).size(px(12.)))
            .on_click(cx.listener(move |s, _, w, cx| {
                cx.stop_propagation();
                s.open_notification(task.clone(), w, cx);
            }))
    }
}
