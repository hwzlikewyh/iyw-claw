use super::*;
impl Document {
    pub(super) fn toggle_fullscreen(&mut self, cx: &mut Context<Self>) {
        self.fullscreen = !self.fullscreen;
        if let Some(modal) = &self.modal {
            let _ = modal.update(cx, |s, cx| {
                s.set_layout(
                    if self.fullscreen {
                        DialogLayout::FileFullscreen
                    } else {
                        DialogLayout::ConversationTools
                    },
                    cx,
                )
            });
        }
        cx.notify();
    }
    pub(super) fn fullscreen_button(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let supported = (matches!(&self.body, Body::Browser(_)) && self.media()) || self.is_pdf();
        if supported {
            let c = Colors::get(cx);
            return Some(
                Button::new("library-pdf-fullscreen")
                    .accessibility_label(if self.fullscreen {
                        "退出全屏"
                    } else {
                        "全屏预览"
                    })
                    .absolute()
                    .right_2()
                    .top_1()
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .bg(c.background)
                    .text_color(c.muted_fg)
                    .child(crate::sidebar_controls::icon(
                        if self.fullscreen {
                            include_bytes!("../assets/dialog/Minimize2.svg").as_slice()
                        } else {
                            include_bytes!("../assets/dialog/Maximize2.svg").as_slice()
                        },
                        16.,
                    ))
                    .on_click(cx.listener(|s, _, _, cx| s.toggle_fullscreen(cx)))
                    .into_any_element(),
            );
        }
        None
    }
    pub(super) fn fullscreen_view(&self, w: &Window, cx: &Context<Self>) -> impl IntoElement {
        div()
            .id("library-preview-fullscreen")
            .relative()
            .w_full()
            .h(w.viewport_size().height)
            .child(self.body(cx))
            .children(self.fullscreen_button(cx))
            .on_key_down(cx.listener(|s, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    s.toggle_fullscreen(cx);
                    cx.stop_propagation();
                }
            }))
    }
}
