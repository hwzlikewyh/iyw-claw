use super::*;
use gpui_kit::component::{
    button::Button,
    menu::{DropdownMenu, PopupMenuItem},
    Disableable,
};
impl Automations {
    pub(super) fn open_notification(
        &mut self,
        task: Value,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let channel = task["config"]["notification_channel_id"]
            .as_i64()
            .map(|id| id as i32);
        self.notification = Some((task, channel));
        self.restore_focus = w.focused(cx);
        w.focus(&self.confirm_focus, cx);
        cx.notify();
    }
    fn notification_picker(&self, selected: Option<i32>, cx: &Context<Self>) -> impl IntoElement {
        let label = selected
            .map(|key| {
                self.channels
                    .iter()
                    .find(|c| id(c) == key)
                    .map(|c| s(c, "name"))
                    .unwrap_or("渠道不可用")
            })
            .unwrap_or("不发送通知")
            .to_owned();
        let channels = self.channels.clone();
        let owner = cx.weak_entity();
        Button::new("notification-channel")
            .outline()
            .w_full()
            .label(label)
            .dropdown_caret(true)
            .disabled(self.busy)
            .dropdown_menu(move |mut menu, _, _| {
                let choices = std::iter::once((None, "不发送通知".to_owned(), true)).chain(
                    channels
                        .iter()
                        .map(|c| (Some(id(c)), s(c, "name").to_owned(), c["enabled"] == true)),
                );
                for (id, label, enabled) in choices {
                    let owner = owner.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label)
                            .checked(selected == id)
                            .disabled(!enabled && selected != id)
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |s, cx| {
                                    if let Some((_, value)) = &mut s.notification {
                                        *value = id;
                                    }
                                    cx.notify();
                                });
                            }),
                    );
                }
                menu
            })
    }
    fn save_notification(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some((task, channel)) = &self.notification else {
            return;
        };
        let Some(current) = self.tasks.iter().find(|t| t["id"] == task["id"]) else {
            self.error = Some("任务已被删除".into());
            cx.notify();
            return;
        };
        if !current["config"].is_object() {
            self.error = Some("任务配置无法读取，请先重新编辑任务".into());
            cx.notify();
            return;
        }
        let task_id = id(current);
        let mut draft = current.clone();
        draft["config"]["notification_channel_id"] = json!(channel);
        self.dismiss_confirmation(w, cx);
        self.perform("automation_update", json!({"id":task_id,"draft":draft}), cx);
    }
    pub(super) fn notification_view(&self, cx: &Context<Self>) -> Option<Div> {
        let (task, channel) = self.notification.as_ref()?;
        let c = Colors::get(cx);
        let card = v_flex()
            .w(px(480.))
            .max_w_full()
            .p_6()
            .gap_4()
            .rounded(px(16.))
            .bg(c.panel)
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text("任务完成通知")),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(c.muted_fg)
                    .child(text(s(task, "name").to_owned())),
            )
            .child(self.notification_picker(*channel, cx))
            .child(
                div()
                    .text_xs()
                    .child(text("任务完成后，通过所选对话渠道发送通知。")),
            )
            .when_some(self.error.clone(), |v, e| {
                v.child(div().text_color(c.danger()).child(text(e)))
            })
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        self.button("cancel-notification", "取消", cx)
                            .on_click(cx.listener(|s, _, w, cx| s.dismiss_confirmation(w, cx))),
                    )
                    .child(
                        self.button("save-notification", "保存", cx)
                            .bg(c.primary)
                            .text_color(white())
                            .on_click(cx.listener(|s, _, w, cx| s.save_notification(w, cx))),
                    ),
            );
        Some(self.task_overlay(card, cx))
    }
}
