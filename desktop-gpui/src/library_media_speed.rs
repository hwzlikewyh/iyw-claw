use super::*;
use gpui_kit::component::{
    menu::{PopupMenu, PopupMenuItem},
    popover::{Popover, PopoverState},
};

impl Document {
    pub(super) fn speed_picker(&self, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let closed = owner.clone();
        Popover::new("media-speed-menu")
            .appearance(false)
            .overlay_closable(false)
            .trigger(
                Trigger::new("media-playback-rate")
                    .ghost()
                    .small()
                    .h(px(28.))
                    .label(format!("{}x", self.playback_rate))
                    .tooltip(format!("播放速度 · {}×", self.playback_rate))
                    .accessibility_label("播放速度")
                    .dropdown_caret(true),
            )
            .on_open_change(move |open, _, cx| {
                if !open {
                    let _ = closed.update(cx, |s, cx| {
                        s.speed_menu = None;
                        s.menu_bounds.set(None);
                        #[cfg(target_os = "windows")]
                        s.clip_stamp.set(None);
                        cx.notify();
                    });
                }
            })
            .content(move |_, w, cx| speed_menu(owner.clone(), w, cx))
    }
}
fn speed_menu(owner: WeakEntity<Document>, w: &mut Window, cx: &mut Context<PopoverState>) -> Div {
    let Some(view) = owner.upgrade() else {
        return div();
    };
    let menu = if let Some(menu) = view.read(cx).speed_menu.clone() {
        menu
    } else {
        let menu = build_menu(&view, w, cx);
        view.update(cx, |s, _| s.speed_menu = Some(menu.clone()));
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
            let next = bounds.first().copied();
            let owner = owner.clone();
            w.defer(cx, move |_, cx| {
                let _ = owner.update(cx, |s, cx| {
                    if s.speed_menu.is_some() && s.menu_bounds.get() != next {
                        s.menu_bounds.set(next);
                        #[cfg(target_os = "windows")]
                        s.clip_stamp.set(None);
                        cx.notify();
                    }
                });
            });
        })
        .child(menu)
}

fn build_menu(
    view: &Entity<Document>,
    w: &mut Window,
    cx: &mut Context<PopoverState>,
) -> Entity<PopupMenu> {
    let rate = view.read(cx).playback_rate;
    let update = view.downgrade();
    PopupMenu::build(w, cx, move |mut menu, _, _| {
        for speed in SPEEDS {
            let update = update.clone();
            menu = menu.item(
                PopupMenuItem::new(format!("{speed}x"))
                    .checked(speed == rate)
                    .on_click(move |_, _, cx| {
                        let _ = update.update(cx, |s, cx| {
                            s.playback_rate = speed;
                            s.media_settings(cx);
                        });
                    }),
            );
        }
        menu.min_w(px(92.))
    })
}
