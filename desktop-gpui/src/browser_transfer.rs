use super::window::Peer;
use super::*;
use gpui_kit::component::{v_flex, ActiveTheme};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static DRAWN: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
pub(super) struct Relay(Arc<Mutex<async_channel::Sender<Notice>>>);

impl Relay {
    pub(super) fn new(sender: async_channel::Sender<Notice>) -> Self {
        Self(Arc::new(Mutex::new(sender)))
    }
    pub(super) fn try_send(&self, event: Notice) -> Result<(), ()> {
        self.0
            .lock()
            .map_err(|_| ())?
            .try_send(event)
            .map_err(|_| ())
    }
    fn redirect(&self, sender: async_channel::Sender<Notice>) {
        if let Ok(mut current) = self.0.lock() {
            *current = sender;
        }
    }
}

pub(super) struct Stage {
    tab: Tab,
    source: Peer,
    image: Option<Arc<RenderImage>>,
    web: Option<Entity<WebView>>,
    relay: Option<Relay>,
    sent: bool,
}

pub(super) fn prepare((source, target): (Peer, Peer), tab: String, cx: &mut App) {
    let stage = begin_move((&source, &target), tab, cx);
    let Some(stage) = stage else {
        let _ = source.browser.update(cx, |s, cx| {
            s.host.returning = false;
            s.tool_notice("页面已切换或尚未就绪。", true, cx)
        });
        if target
            .browser
            .upgrade()
            .is_some_and(|b| b.read(cx).host.detached())
        {
            target.close(cx);
        }
        return;
    };
    let result = target.window.update(cx, |_, w, cx| {
        target
            .browser
            .update(cx, |b, cx| {
                b.show_active(false, cx);
                if let Some(web) = &stage.web {
                    if !reparent(web, w, cx) {
                        b.show_active(true, cx);
                        return false;
                    }
                }
                b.host.incoming = Some(stage);
                cx.notify();
                true
            })
            .unwrap_or(false)
    });
    if !matches!(result, Ok(true)) {
        let _ = source.window.update(cx, |_, w, cx| {
            let _ = source.browser.update(cx, |s, cx| s.transfer_failed(w, cx));
        });
    }
}

fn begin_move((source, target): (&Peer, &Peer), tab: String, cx: &mut App) -> Option<Stage> {
    source
        .browser
        .update(cx, |s, cx| {
            s.host.opening = false;
            if !s.can_move() || s.state.active.as_deref() != Some(&tab) {
                return None;
            }
            let tab = s.current()?.clone();
            let web = s.pages.get(&tab.id).cloned();
            let image = s.surface.as_ref().and_then(|v| v.read(cx).handoff_frame());
            if tab.url != "about:blank" && web.is_none() && image.is_none() {
                return None;
            }
            let relay = s.host.relays.get(&tab.id).cloned();
            s.host.outgoing = Some(target.clone());
            s.show_active(false, cx);
            cx.notify();
            Some(Stage {
                tab,
                source: source.clone(),
                image,
                web,
                relay,
                sent: false,
            })
        })
        .ok()
        .flatten()
}

#[cfg(windows)]
fn reparent(web: &Entity<WebView>, w: &Window, cx: &mut App) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use wry::WebViewExtWindows;
    let Ok(handle) = HasWindowHandle::window_handle(w) else {
        return false;
    };
    let RawWindowHandle::Win32(native) = handle.as_raw() else {
        return false;
    };
    web.update(cx, |v, _| {
        v.hide();
        if v.raw().reparent(native.hwnd.get()).is_err() {
            return false;
        }
        v.show();
        true
    })
}

#[cfg(not(windows))]
fn reparent(_: &Entity<WebView>, _: &Window, _: &mut App) -> bool {
    false
}

impl Browser {
    pub(super) fn staged_view(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let stage = self.host.incoming.as_ref()?;
        let image = stage.image.clone();
        let owner = cx.weak_entity();
        let scheduled = stage.sent;
        let paint = canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                if let Some(image) = image {
                    let _ = w.paint_image(bounds, bounds, Corners::all(px(0.)), image, 0, false);
                }
                if !scheduled {
                    w.on_next_frame(move |_, cx| {
                        let _ = owner.update(cx, |b, cx| b.commit_drawn(cx));
                    });
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full();
        Some(
            v_flex()
                .relative()
                .size_full()
                .bg(cx.theme().background)
                .children(stage.web.iter().cloned())
                .child(paint)
                .into_any_element(),
        )
    }

    fn commit_drawn(&mut self, cx: &mut Context<Self>) {
        let Some(stage) = &mut self.host.incoming else {
            return;
        };
        if stage.sent {
            return;
        }
        stage.sent = true;
        let request = json!({"action":"transfer","tab":stage.tab.id,"destination":self.state.host,
            "index":self.state.tabs.len(), "generation":stage.tab.host_generation, "frame":DRAWN.fetch_add(1,Ordering::Relaxed)});
        if stage
            .source
            .browser
            .update(cx, |b, _| b.commands.try_send(request).is_ok())
            .unwrap_or(false)
        {
            return;
        }
        self.finish_stage(false, cx);
    }

    pub(super) fn finish_move(&mut self, next: &Snapshot, w: &mut Window, cx: &mut Context<Self>) {
        if next.move_error.is_some() {
            self.transfer_failed(w, cx);
        } else if let Some(id) = &next.moved {
            self.surface = None;
            if let Some(target) = self.host.outgoing.take() {
                let _ = target.browser.update(cx, |b, cx| b.finish_stage(true, cx));
                if self.host.detached() && next.tabs.is_empty() {
                    if self.host.returning {
                        if let Some(activate) = self.host.restore_active.take().filter(|t| t != id)
                        {
                            let _ = target.browser.update(cx, |b, _| {
                                b.send(json!({"action":"activate","tab":activate}))
                            });
                        }
                    }
                    self.peer(cx).close(cx);
                } else if self.host.returning {
                    self.return_next(w, cx);
                }
            } else if let Some(index) = next.tabs.iter().position(|tab| &tab.id == id) {
                self.tab_scroll.scroll_to_item(index);
            }
        }
        if self
            .host
            .incoming
            .as_ref()
            .is_some_and(|p| next.tabs.iter().any(|t| t.id == p.tab.id))
        {
            self.host.incoming = None;
        }
    }

    pub(super) fn transfer_failed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(peer) = self.host.outgoing.take() {
            let _ = peer.browser.update(cx, |b, cx| b.finish_stage(false, cx));
            if let Some(view) = self.state.active.as_ref().and_then(|id| self.pages.get(id)) {
                reparent(view, w, cx);
            }
            self.show_active(true, cx);
        }
        self.host.opening = false;
        self.host.returning = false;
        self.tool_notice("页签移动失败，原页面已保留。", true, cx);
    }

    fn finish_stage(&mut self, success: bool, cx: &mut Context<Self>) {
        if !success {
            self.host.incoming = None;
            if self.host.detached() && self.state.tabs.is_empty() {
                self.peer(cx).close(cx);
            }
            self.show_active(true, cx);
        } else if let Some(p) = &self.host.incoming {
            if let Some(web) = &p.web {
                self.pages.insert(p.tab.id.clone(), web.clone());
            }
            if let Some(relay) = &p.relay {
                relay.redirect(self.events.clone());
                self.host.relays.insert(p.tab.id.clone(), relay.clone());
            }
            self.send(json!({"action":"refresh"}));
        }
        cx.notify();
    }

    pub(super) fn reorder(&mut self, tab: &str, index: usize, cx: &mut Context<Self>) {
        if !self.can_move() {
            return;
        }
        let Some(page) = self.state.tabs.iter().find(|t| t.id == tab) else {
            return;
        };
        if self
            .state
            .tabs
            .get(index)
            .is_some_and(|item| item.id == tab)
        {
            return;
        }
        self.send(json!({"action":"transfer","destination":self.state.host,"tab":tab,
            "index":index,"generation":page.host_generation,"frame":DRAWN.fetch_add(1,Ordering::Relaxed)}));
        cx.notify();
    }
}
