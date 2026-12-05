use crate::workspace::Workspace;
use gpui_kit::*;
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Panel {
    Space,
    Network,
}

#[derive(Default)]
pub(crate) struct TitlePopover {
    pub spaces: Rc<Cell<Bounds<Pixels>>>,
    pub network: Rc<Cell<Bounds<Pixels>>>,
    active: Option<(Panel, FocusHandle)>,
    previous: Option<FocusHandle>,
}

impl Workspace {
    pub(crate) fn close_title_popover(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.title_popover.active.take().is_none() {
            return;
        }
        self.network.stop_sampling();
        if let Some(previous) = self.title_popover.previous.take() {
            w.focus(&previous, cx);
        }
        self.show_web_layers(self.dialog_count == 0, cx);
        cx.notify();
    }

    pub(crate) fn toggle_title_popover(
        &mut self,
        panel: Panel,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog_count > 0 {
            return;
        }
        if self
            .title_popover
            .active
            .as_ref()
            .is_some_and(|(open, _)| *open == panel)
        {
            self.close_title_popover(w, cx);
            return;
        }
        if self.title_popover.active.is_none() {
            self.title_popover.previous = w.focused(cx);
        }
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        self.title_popover.active = Some((panel, focus));
        self.show_web_layers(false, cx);
        self.network.stop_sampling();
        if panel == Panel::Network {
            self.sample_traffic(cx);
        }
        cx.notify();
    }

    pub(crate) fn title_popover_layer(&self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let (panel, focus) = self.title_popover.active.as_ref()?;
        let (anchor, card) = match panel {
            Panel::Space => (
                self.title_popover.spaces.get(),
                crate::chrome_workspace_switch::picker(self, cx.weak_entity(), w, cx),
            ),
            Panel::Network => (self.title_popover.network.get(), self.network_card(w, cx)),
        };
        let at = anchor.bottom_right() + point(px(0.), w.rem_size() * 0.5);
        let outside = div().absolute().inset_0().occlude().on_mouse_down(
            MouseButton::Left,
            cx.listener(|s, e: &MouseDownEvent, w, cx| {
                if s.title_popover.network.get().contains(&e.position) {
                    s.toggle_title_popover(Panel::Network, w, cx);
                } else if s.home.account.profile.logged_in
                    && s.title_popover.spaces.get().contains(&e.position)
                {
                    s.toggle_title_popover(Panel::Space, w, cx);
                } else {
                    s.close_title_popover(w, cx);
                }
            }),
        );
        Some(
            div()
                .absolute()
                .inset_0()
                .track_focus(focus)
                .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                    if e.keystroke.key == "escape" {
                        cx.stop_propagation();
                        s.close_title_popover(w, cx);
                    }
                }))
                .child(outside)
                .child(
                    anchored()
                        .anchor(Anchor::TopRight)
                        .position(at)
                        .snap_to_window_with_margin(px(8.))
                        .child(card.id("title-popover-card").occlude()),
                ),
        )
    }
}
