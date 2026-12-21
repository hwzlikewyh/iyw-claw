use super::*;
pub(super) struct Notifications {
    api: Service,
    id: i64,
    mode: String,
    busy: bool,
    error: Option<String>,
}
impl Notifications {
    pub(super) fn new(api: Service, id: i64, cx: &mut Context<Self>) -> Self {
        let mut s = Self {
            api,
            id,
            mode: "off".into(),
            busy: false,
            error: None,
        };
        s.request(None, cx);
        s
    }
    fn request(&mut self, mode: Option<&'static str>, cx: &mut Context<Self>) {
        if self.busy || mode.is_some_and(|mode| mode == self.mode) {
            return;
        }
        self.busy = true;
        self.error = None;
        let (api, id) = (self.api.clone(), self.id);
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if let Some(mode) = mode {
                        let _: Value = api.call(
                            "set_artifact_notification_mode",
                            json!({"channelId":id,"mode":mode}),
                        )?;
                        return Ok(mode.to_owned());
                    }
                    api.call::<String>("get_artifact_notification_mode", json!({"channelId":id}))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(mode) => s.mode = mode,
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
impl Render for Notifications {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let mut controls = h_flex().w_full().p_1().rounded_md().bg(c.muted);
        for mode in ["off", "auto", "always"] {
            let selected = self.mode == mode;
            controls = controls.child(
                gpui_kit::base::Button::new(mode)
                    .accessibility_label(label(&["artifactNotifications", mode]))
                    .selected(selected)
                    .disabled(self.busy || self.error.is_some())
                    .flex_1()
                    .min_w_0()
                    .min_h(rems(2.))
                    .px_2()
                    .rounded(px(4.))
                    .text_sm()
                    .line_height(rems(1.25))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(selected, |b| b.bg(c.background).shadow_sm())
                    .child(label(&["artifactNotifications", mode]))
                    .on_click(cx.listener(move |s, _, _, cx| s.request(Some(mode), cx))),
            );
        }
        v_flex()
            .w(rems(18.))
            .max_w_full()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .line_height(rems(1.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(label(&["artifactNotifications", "title"])),
            )
            .child(controls)
            .when(self.error.is_some(), |v| {
                v.child(
                    h_flex()
                        .gap_2()
                        .child(form::status(
                            &label(&["artifactNotifications", "loadFailed"]),
                            true,
                            cx,
                        ))
                        .child(
                            Button::new("reload-artifact-mode")
                                .ghost()
                                .size_8()
                                .rounded(px(26.))
                                .icon(IconName::RefreshCw)
                                .accessibility_label(label(&["artifactNotifications", "retry"]))
                                .tooltip(label(&["artifactNotifications", "retry"]))
                                .on_click(cx.listener(|s, _, _, cx| s.request(None, cx))),
                        ),
                )
            })
    }
}
