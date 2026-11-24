use crate::workspace::Workspace;
use gpui_kit::{component::h_flex, *};

impl Workspace {
    pub(super) fn composer_toolbar(&self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let owner = cx.weak_entity();
        let compact = self.controls.compact;
        let bar = h_flex()
            .w_full()
            .min_w_0()
            .items_end()
            .gap_2()
            .child(self.quick_message_menu(cx))
            .child(if compact {
                self.compact_selectors(cx).into_any_element()
            } else {
                self.session_selectors(w, cx).into_any_element()
            })
            .child(div().flex_1().min_w_0())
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
