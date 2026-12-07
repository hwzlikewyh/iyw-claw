use super::detail::Detail;
use super::*;
impl Detail {
    pub(super) fn transcript(&self, _: &Window, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let layout = self.history.layout.clone();
        let list = list(layout.clone(), move |index, w, cx| {
            let Some(view) = owner.upgrade() else {
                return div().into_any_element();
            };
            view.update(cx, |s, cx| {
                if index == 0 {
                    return div()
                        .when(s.history.first() > 0, |v| {
                            v.child(
                                Button::new("channel-older-messages")
                                    .ghost()
                                    .h_9()
                                    .w_full()
                                    .rounded(px(26.))
                                    .label(label(&["runtime", "olderMessages"]))
                                    .disabled(s.older)
                                    .on_click(cx.listener(|s, _, _, cx| s.load(true, cx))),
                            )
                        })
                        .into_any_element();
                }
                let host = crate::message_image::PictureHost {
                    api: Some(s.host.api.clone()),
                    workspace: s.host.workspace.clone(),
                    reading: !s.history.layout.is_following_tail(),
                    gallery: Default::default(),
                };
                if index <= s.history.len() {
                    return s
                        .history
                        .row(index - 1)
                        .1
                        .channel_message(&host, w, cx)
                        .into_any_element();
                }
                let mut tail = v_flex();
                if let Some((_, turn)) = s.history.pending_row() {
                    tail = tail.child(turn.channel_message(&host, w, cx));
                }
                if !s.live.is_empty() {
                    tail = tail.child(
                        v_flex()
                            .px_4()
                            .py_3()
                            .gap_2()
                            .border_b_1()
                            .border_color(Colors::get(cx).border)
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("助手"),
                            )
                            .child(s.live.channel_message(&host, w, cx)),
                    );
                }
                if s.history.is_empty() && s.live.is_empty() {
                    tail = tail.child(
                        form::status(
                            &label(&[
                                "runtime",
                                if s.loading {
                                    "loading"
                                } else if s.history_error.is_some() {
                                    "historyUnavailable"
                                } else {
                                    "noMessages"
                                },
                            ]),
                            false,
                            cx,
                        )
                        .p_6(),
                    );
                }
                tail.into_any_element()
            })
        })
        .size_full();
        let observer = cx.weak_entity();
        layout.set_scroll_handler(move |event, _, cx| {
            let _ = observer.update(cx, |_, cx| {
                if !event.is_following_tail {
                    cx.notify();
                }
            });
        });
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(list)
            .when(!layout.is_following_tail(), |v| {
                v.child(
                    Button::new("channel-transcript-latest")
                        .secondary()
                        .h_8()
                        .px_3()
                        .rounded(px(26.))
                        .icon(IconName::ArrowDown)
                        .label(label(&["runtime", "latest"]))
                        .absolute()
                        .bottom_3()
                        .right_4()
                        .shadow_sm()
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.history.layout.set_follow_mode(FollowMode::Tail);
                            cx.notify();
                        })),
                )
            })
    }
}
