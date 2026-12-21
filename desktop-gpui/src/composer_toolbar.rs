use crate::workspace::Workspace;
use gpui_kit::{prelude::FluentBuilder,component::h_flex, *};

impl Workspace {
    pub(super) fn composer_toolbar(&self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let owner = cx.weak_entity();
        let draft = self.draft.clone();
        let compact = self.controls.compact;
        let bar = h_flex()
            .w_full()
            .min_w_0()
            .items_center()
            .gap_1()
            .child(self.quick_message_menu(w,cx))
            .child(if let Some((topic,bot))=self.chat_recipient(){
                self.bot_selectors((topic,bot,compact),cx)
            } else if compact {
                self.compact_selectors(cx).into_any_element()
            } else {
                self.session_selectors(w, cx).into_any_element()
            })
            .child(div().flex_1().min_w_0().self_stretch().cursor_text()
                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                    draft.update(cx, |input, cx| input.focus(w, cx));
                }))
            .child(self.composer_ui_toggle(w, cx))
            .child(self.session_usage_ring(cx))
            .when(self.streaming && self.can_send_draft && !self.side.command, |b| b.child(self.followup_send(cx)))
            .child(self.send_control(cx));
        div()
            .w_full()
            .min_w_0()
            .on_children_prepainted(move |children, w, cx| {
                let Some(bounds) = children.first() else {
                    return;
                };
                let narrow = bounds.size.width < w.rem_size() * 30.;
                if narrow != compact {
                    let owner = owner.clone();
                    w.defer(cx, move |_, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            if s.controls.compact != narrow {
                                s.controls.compact = narrow;
                                cx.notify();
                            }
                        });
                    });
                }
            })
            .child(bar)
    }
}
