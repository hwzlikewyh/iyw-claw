use super::*;
use gpui_kit::component::{v_flex, ActiveTheme, TitleBar};
use std::cell::RefCell;
use std::rc::Rc;

pub(super) type Source = (
    WeakEntity<Workspace>,
    Service,
    crate::browser_downloads::Downloads,
);
type Registry = Rc<RefCell<Vec<Peer>>>;

#[derive(Clone)]
pub(super) struct Peer {
    pub browser: WeakEntity<Browser>,
    pub window: AnyWindowHandle,
}

#[derive(Clone)]
pub(super) struct Origin {
    home: Peer,
    peers: Registry,
    tab: String,
}

pub(super) struct WindowState {
    home: Option<Peer>,
    peers: Registry,
    pub window: AnyWindowHandle,
    #[cfg(windows)]
    pub page_bounds: Rc<std::cell::Cell<Bounds<Pixels>>>,
    pub relays: HashMap<String, super::transfer::Relay>,
    pub incoming: Option<transfer::Stage>,
    pub outgoing: Option<Peer>,
    pub waiting: Option<(Peer, String)>,
    pub opening: bool,
    pub returning: bool,
    pub restore_active: Option<String>,
}

impl WindowState {
    pub(super) fn new(origin: Option<Origin>, w: &mut Window, cx: &mut Context<Browser>) -> Self {
        let window = w.window_handle();
        let peers = origin.as_ref().map(|o| o.peers.clone()).unwrap_or_default();
        let home = origin.as_ref().map(|o| o.home.clone());
        let waiting = origin.map(|o| (o.home, o.tab));
        let browser = cx.weak_entity();
        if home.is_some() {
            peers.borrow_mut().push(Peer {
                browser: browser.clone(),
                window,
            });
            w.on_window_should_close(cx, move |w, cx| {
                browser
                    .update(cx, |b, cx| b.close_detached(w, cx))
                    .unwrap_or(true)
            });
        }
        cx.on_release(|b, cx| b.release_window(cx)).detach();
        Self {
            home,
            peers,
            window,
            #[cfg(windows)]
            page_bounds: Default::default(),
            waiting,
            relays: HashMap::new(),
            incoming: None,
            outgoing: None,
            opening: false,
            returning: false,
            restore_active: None,
        }
    }

    pub(super) fn main_window(&self) -> Option<AnyWindowHandle> {
        self.home.as_ref().map(|p| p.window)
    }

    pub(super) fn detached(&self) -> bool {
        self.home.is_some()
    }

    pub(super) fn busy(&self) -> bool {
        self.opening || self.incoming.is_some() || self.outgoing.is_some() || self.waiting.is_some()
    }

    pub(super) fn owner_of(&self, tab: &str, cx: &App) -> Option<Peer> {
        self.peers
            .borrow()
            .iter()
            .find(|peer| {
                peer.browser
                    .upgrade()
                    .is_some_and(|b| b.read(cx).state.tabs.iter().any(|t| t.id == tab))
            })
            .cloned()
    }
}

impl Peer {
    pub(super) fn close(&self, cx: &mut App) {
        let window = self.window;
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, w, _| w.remove_window());
        });
    }
}

impl Browser {
    pub(super) fn peer(&self, cx: &Context<Self>) -> Peer {
        Peer {
            browser: cx.weak_entity(),
            window: self.host.window,
        }
    }

    fn release_window(&mut self, cx: &mut App) {
        if !self.host.detached() {
            let peers = std::mem::take(&mut *self.host.peers.borrow_mut());
            for peer in peers {
                peer.close(cx);
            }
        } else {
            self.host
                .peers
                .borrow_mut()
                .retain(|p| p.window != self.host.window);
            if let Some((from, _)) = self.host.waiting.take() {
                let _ = from.browser.update(cx, |s, cx| {
                    s.host.opening = false;
                    s.host.returning = false;
                    cx.notify();
                });
            }
        }
    }

    pub(super) fn settings(&self, w: &mut Window, cx: &mut Context<Self>) {
        let owner = self.owner.clone();
        let open = move |w: &mut Window, cx: &mut App| {
            let _ = owner.update(cx, |s, cx| s.open_settings_section("general", w, cx));
        };
        if let Some(home) = self.host.main_window() {
            let _ = home.update(cx, |_, w, cx| open(w, cx));
        } else {
            open(w, cx);
        }
    }

    pub(super) fn toggle_window(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.can_move() {
            return;
        }
        let Some(tab) = self.state.active.clone() else {
            return;
        };
        self.host.opening = true;
        if let Some(home) = self.host.home.clone() {
            let source = self.peer(cx);
            w.defer(cx, move |_, cx| request_dock(source, home, tab, cx));
        } else {
            self.open_detached(tab, w, cx);
        }
        cx.notify();
    }

    pub(super) fn can_move(&self) -> bool {
        self.state.transfers
            && !self.host.busy()
            && !self.tools.covering()
            && !self.creating
            && self.closing.is_none()
            && self.prompt.is_none()
            && self.choosing.is_none()
            && !self.disconnected
            && self
                .current()
                .is_some_and(|t| !self.pending.contains_key(&t.id) && !self.loading.contains(&t.id))
    }

    fn open_detached(&self, tab: String, w: &mut Window, cx: &mut Context<Self>) {
        let source = (self.owner.clone(), self.api.clone(), self.downloads.clone());
        let home = self.peer(cx);
        let origin = Origin {
            home: home.clone(),
            peers: self.host.peers.clone(),
            tab,
        };
        let display = w.display(cx).map(|d| d.id());
        w.defer(cx, move |_, cx| {
            let options = crate::window_geometry::options(
                display,
                (size(px(1000.), px(760.)), size(px(520.), px(380.))),
                cx,
            );
            crate::window_geometry::open(
                options,
                cx,
                move |w, cx| {
                    w.set_window_title("内置浏览器");
                    cx.new(|cx| Browser::new(source, Some(origin), (w, cx)))
                },
                move |result, cx| {
                    if result.is_err() {
                        let _ = home.browser.update(cx, |s, cx| {
                            s.host.opening = false;
                            s.tool_notice("浏览器窗口未能打开。", true, cx);
                        });
                    }
                    if home.browser.upgrade().is_none() {
                        if let Ok((win, _)) = result {
                            let _ = win.update(cx, |_, w, _| w.remove_window());
                        }
                    }
                },
            );
        });
    }

    pub(super) fn host_ready(&mut self, cx: &mut Context<Self>) {
        if self.host.waiting.is_some() {
            if self.state.host.is_empty() && self.state.error.is_none() {
                return;
            }
            let Some((source, tab)) = self.host.waiting.take() else {
                return;
            };
            let target = self.peer(cx);
            if self.state.error.is_some() || !self.state.transfers {
                let _ = source.browser.update(cx, |s, cx| {
                    s.host.opening = false;
                    s.host.returning = false;
                    s.tool_notice("未能连接目标浏览器窗口。", true, cx);
                });
                if self.host.detached() {
                    target.close(cx);
                }
                return;
            }
            // 释放目标窗口的当前借用后再挂载原视图。
            cx.defer(move |cx| transfer::prepare((source, target), tab, cx));
        }
    }

    pub(super) fn window_header(&self, cx: &App) -> Div {
        let title = self
            .current()
            .map(|t| t.title.trim())
            .filter(|t| !t.is_empty())
            .unwrap_or("内置浏览器");
        v_flex()
            .w_full()
            .flex_shrink_0()
            .bg(cx.theme().background)
            .child(
                TitleBar::new()
                    .h(px(32.))
                    .child(div().px_3().text_sm().truncate().child(title.to_string())),
            )
    }
}

fn request_dock(source: Peer, home: Peer, tab: String, cx: &mut App) {
    let fallback = source.browser.clone();
    let result = home.window.update(cx, |_, w, cx| {
        let _ = home.browser.update(cx, |b, cx| {
            if b.host.busy() {
                let _ = source.browser.update(cx, |s, cx| {
                    s.host.opening = false;
                    s.host.returning = false;
                    cx.notify();
                });
                return;
            }
            b.host.waiting = Some((source, tab));
            b.visible = true;
            b.send(json!({"action":"register","detached":false}));
            b.send(json!({"action":"visible","visible":true}));
            let _ = b.owner.update(cx, |_, cx| cx.notify());
            cx.notify();
            w.activate_window();
        });
    });
    if result.is_err() {
        let _ = fallback.update(cx, |s, cx| {
            s.host.opening = false;
            s.host.returning = false;
            s.tool_notice("主工作台已关闭。", true, cx);
        });
    }
}
