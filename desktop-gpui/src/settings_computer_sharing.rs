use super::*;
impl Computer {
    pub(super) fn sharing_view(&self, cx: &Context<Self>) -> Div {
        let windows = self.shared["shared"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|w| w["wholeApp"] != true && w["wholeScreen"] != true)
            .count();
        let apps = self.shared["apps"].as_array().map_or(0, Vec::len);
        let count = windows + apps + usize::from(!self.shared["screen"].is_null());
        let caption = if count == 0 {
            label(&["share"])
        } else {
            crate::native_language::count_label(&label(&["manageShared"]), count)
        };
        let buttons = h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("manage-computer-sharing")
                    .primary()
                    .h_8()
                    .px_3()
                    .text_sm()
                    .line_height(rems(1.25))
                    .rounded(px(26.))
                    .icon(IconName::Monitor)
                    .label(caption)
                    .disabled(self.busy)
                    .on_click(
                        cx.listener(|s, _, w, cx| picker::Picker::open(s.api.clone(), w, cx)),
                    ),
            )
            .when(count > 0, |v| {
                v.child(
                    Button::new("stop-computer-sharing")
                        .danger()
                        .h_8()
                        .px_3()
                        .text_sm()
                        .line_height(rems(1.25))
                        .rounded(px(26.))
                        .icon(IconName::Square)
                        .label(label(&["stop"]))
                        .disabled(self.busy)
                        .on_click(cx.listener(|s, _, _, cx| s.stop_sharing(cx))),
                )
            });
        section(
            v_flex()
                .gap_3()
                .child(heading(
                    (
                        label(&["sharingTitle"]),
                        label(&["sharingHint"]),
                        Some(IconName::Monitor),
                    ),
                    None,
                    cx,
                ))
                .child(buttons),
            cx,
        )
    }
    fn stop_sharing(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>("computer_stop", json!({})) })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                if let Err(error) = result {
                    s.error = Some(error);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
