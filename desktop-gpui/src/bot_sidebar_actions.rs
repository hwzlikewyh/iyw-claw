use super::*;
use crate::sidebar_controls::icon;

impl Workspace {
    pub(super) fn bot_action(&self, id: impl Into<ElementId>, (label, glyph): (&'static str, IconName), cx: &App) -> Bare {
        let fg = cx.theme().foreground;
        Bare::new(id)
            .accessibility_label(label)
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .when(self.dialog_count == 0, |button| button.tooltip(move |w, cx| Tooltip::new(label).build(w, cx)))
            .size_6()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .cursor_pointer()
            .opacity(0.)
            .text_color(cx.theme().muted_foreground.opacity(0.9))
            .hover(move |v| v.text_color(fg))
            .group_hover("bot-row", |v| v.opacity(1.))
            .focus_visible(move |v| v.opacity(1.).text_color(fg))
            .child(Icon::from(glyph).size(px(TREE_ICON)))
    }

    pub(super) fn bot_item_menu(&self, key: (&'static str, i32), name: &str, cx: &Context<Self>) -> impl IntoElement {
        let (kind, id) = key;
        let label = if kind == "group" {
            "删除群聊"
        } else {
            "删除话题"
        };
        let owner = cx.weak_entity();
        let epoch = self.controls.epoch;
        let button = Button::new(("bot-more", id as usize))
            .ghost()
            .size_6()
            .rounded(px(8.))
            .icon(Icon::from(IconName::Ellipsis).size(px(TREE_ICON)))
            .accessibility_label(format!("{name} 的更多操作"))
            .tooltip("更多操作")
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let owner = owner.clone();
                menu.item(
                    PopupMenuItem::new(label)
                        .icon(icon(include_bytes!("../assets/dialog/Trash2.svg"), TREE_ICON))
                        .danger()
                        .on_click(move |_, w, cx| {
                            let _ = owner.update(cx, |s, cx| {
                                if s.controls.epoch == epoch {
                                    s.confirm_delete_bot(key, w, cx);
                                }
                            });
                        }),
                )
            })
            .on_open_change(cx.listener(move |s, open, _, cx| {
                if *open || s.bots.menu_target == Some(key) {
                    s.bots.menu_target = open.then_some(key);
                    cx.notify();
                }
            }));
        div()
            .id((kind, id as usize))
            .size_6()
            .flex_shrink_0()
            .when(self.bots.menu_target != Some(key), |v| {
                v.opacity(0.)
                    .group_hover("bot-row", |v| v.opacity(1.))
                    .in_focus(|v| v.opacity(1.))
            })
            .child(button)
    }
}
