use super::*;
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button as Trigger, ButtonVariants},
        menu::{PopupMenu, PopupMenuItem},
        popover::{Popover, PopoverState},
        Sizable,
    },
};

impl Preview {
    pub(super) fn more_menu(&self, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let close = owner.clone();
        let unavailable =
            self.saving || self.item.status != "available" || self.item.kind == "directory";
        Popover::new("artifact-more-menu")
            .appearance(false)
            .overlay_closable(false)
            .trigger(
                Trigger::new("artifact-more")
                    .ghost()
                    .small()
                    .accessibility_label("更多操作")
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
            .content(move |_, w, cx| content((owner.clone(), unavailable), w, cx))
    }
}

fn content(
    (owner, unavailable): (WeakEntity<Preview>, bool),
    w: &mut Window,
    cx: &mut Context<PopoverState>,
) -> Div {
    let Some(view) = owner.upgrade() else {
        return div();
    };
    let menu = if let Some(menu) = view.read(cx).menu.clone() {
        menu
    } else {
        let actions = owner.clone();
        let menu = PopupMenu::build(w, cx, move |menu, _, _| {
            items(menu, actions.clone(), unavailable)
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
                    if s.menu.is_none() { return; }
                    if let Some(body) = &s.body {
                        body.set_occlusion(Some(bounds), cx);
                    }
                });
            });
        })
        .child(menu)
}

fn items(menu: PopupMenu, owner: WeakEntity<Preview>, unavailable: bool) -> PopupMenu {
    let save = owner.clone();
    menu.item(
        PopupMenuItem::new("下载")
            .icon(Icon::from(IconName::Download))
            .disabled(unavailable)
            .on_click(move |_, w, cx| {
                let owner = save.clone();
                w.defer(cx, move |w, cx| {
                    let _ = owner.update(cx, |s, cx| s.save(w, cx));
                });
            }),
    )
    .item(
        PopupMenuItem::new("复制路径")
            .icon(Icon::from(IconName::Copy))
            .on_click(move |_, _, cx| {
                if let Some(view) = owner.upgrade() {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        view.read(cx).item.path.clone(),
                    ));
                }
            }),
    )
}
