use super::*;
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button as Trigger, ButtonVariants},
        menu::PopupMenu,
        popover::{Popover, PopoverState},
        Sizable,
    },
};

impl Preview {
    pub(super) fn more_menu(&self, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let close = owner.clone();
        Popover::new("artifact-more-menu")
            .appearance(false)
            .overlay_closable(false)
            .trigger(
                Trigger::new("artifact-more")
                    .ghost()
                    .small()
                    .accessibility_label("更多操作")
                    .size_8().rounded_full().tooltip("更多操作")
                    .icon(IconName::Ellipsis),
            )
            .on_open_change(move |open, _, cx| {
                if !*open {
                    let _ = close.update(cx, |s, cx| {
                        s.menu = None;
                        if let Some(body) = &s.body {
                            body.set_occlusion(None, cx);
                        }
                    });
                }
            })
            .content(move |_, w, cx| content(owner.clone(), w, cx))
    }
}

fn content(owner: WeakEntity<Preview>, w: &mut Window, cx: &mut Context<PopoverState>) -> Div {
    let Some(view) = owner.upgrade() else {
        return div();
    };
    let menu = if let Some(menu) = view.read(cx).menu.clone() {
        menu
    } else {
        let actions = view.read(cx).operations.clone();
        let item = view.read(cx).item.clone();
        let menu = PopupMenu::build(w, cx, move |menu, _, cx| {
            actions.update(cx, |s, cx| {
                let menu = s.menu(menu, item.clone(), cx);
                s.channel_menu(menu, item.clone(), cx)
            })
        });
        view.update(cx, |s, _| s.menu = Some(menu.clone()));
        menu.focus_handle(cx).focus(w, cx);
        let popup = cx.weak_entity();
        w.subscribe(&menu, cx, move |_, _: &DismissEvent, w, cx| {
            let _ = popup.update(cx, |s, cx| s.dismiss(w, cx));
        })
        .detach();
        menu
    };
    div()
        .on_children_prepainted(move |bounds, w, cx| {
            let Some(bounds) = bounds.first().copied() else {
                return;
            };
            let owner = owner.clone();
            w.defer(cx, move |_, cx| {
                let _ = owner.update(cx, |s, cx| {
                    if s.menu.is_none() {
                        return;
                    }
                    if let Some(body) = &s.body {
                        body.set_occlusion(Some(bounds), cx);
                    }
                });
            });
        })
        .child(menu)
}
