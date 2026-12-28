use crate::browser_downloads::Item as DownloadItem;
use crate::{service::Service, workspace::Workspace};
use gpui_kit::{
    component::input::{InputEvent, InputState},
    *,
};
use gpui_webview::WebView;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;

const DOWNLOAD_REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);
#[path = "browser_activity.rs"]
mod activity;
#[path = "browser_chromix.rs"]
mod chromix;
#[path = "browser_find.rs"]
mod find;
#[path = "browser_local_tabs.rs"]
mod local_tabs;
#[path = "browser_native_agent.rs"]
mod native_agent;
#[path = "browser_page.rs"]
mod page;
#[path = "browser_panel_downloads.rs"]
mod panel_downloads;
#[path = "browser_prompts.rs"]
mod prompts;
#[path = "browser_site_data.rs"]
mod site_data;
#[path = "browser_tabs.rs"]
mod tabs;
#[path = "browser_tools.rs"]
mod tools;
#[path = "browser_transfer.rs"]
mod transfer;
#[path = "browser_transport.rs"]
mod transport;
#[path = "browser_panel_view.rs"]
mod view;
#[path = "browser_window.rs"]
mod window;
#[path = "browser_window_close.rs"]
mod window_close;

#[derive(Clone, Deserialize)]
struct Tab {
    id: String,
    url: String,
    title: String,
    #[serde(default)]
    generation: u64,
    #[serde(skip)]
    host_generation: u64,
    #[serde(default, rename = "pageErrors")]
    page_errors: u32,
}
#[derive(Default, Deserialize)]
struct Snapshot {
    #[serde(default)]
    full: bool,
    #[serde(default)]
    host: String,
    #[serde(default)]
    ack: bool,
    #[serde(default)]
    tabs: Vec<Tab>,
    active: Option<String>,
    #[serde(default)]
    downloads: Vec<crate::browser_downloads::Remote>,
    #[serde(default, rename = "pageTools")]
    page_tools: bool,
    #[serde(default)]
    transfers: bool,
    moved: Option<String>,
    #[serde(rename = "moveError")]
    move_error: Option<String>,
    #[serde(rename = "toolReply")]
    reply: Option<tools::Reply>,
    #[serde(default)]
    held: bool,
    reason: Option<String>,
    login: Option<String>,
    prompt: Option<prompts::Request>,
    error: Option<String>,
}
enum Notice {
    Snapshot(Snapshot),
    FrameState(u64, Snapshot),
    StreamIssue(Value, String),
    Activity(String, bool),
    Failed(String),
    Page(String, String),
    Title(String, String),
    DownloadsChanged,
}
pub(crate) struct Browser {
    owner: WeakEntity<Workspace>,
    api: Service,
    address: Entity<InputState>,
    find: Option<Entity<InputState>>,
    tab_scroll: ScrollHandle,
    activity: activity::Activity,
    tools: tools::Tools,
    host: window::WindowState,
    state: Snapshot,
    surface: Option<Entity<chromix::Surface>>,
    closing: Option<String>,
    prompt: Option<Entity<prompts::Dialog>>,
    choosing: Option<String>,
    pages: HashMap<String, Entity<WebView>>,
    site_data: Option<Value>,
    loading: std::collections::HashSet<String>,
    pending: HashMap<String, page::PendingPage>,
    initialized: bool,
    link_url: Option<String>,
    creating: bool,
    commands: async_channel::Sender<Value>,
    events: async_channel::Sender<Notice>,
    visible: bool,
    window_visible: bool,
    error: Option<String>,
    disconnected: bool,
    downloads: crate::browser_downloads::Downloads,
    download_items: Vec<DownloadItem>,
    download_polling: bool,
}
#[path = "browser_workspace.rs"]
mod workspace;
impl Browser {
    pub(crate) fn opened(&self) -> bool {
        self.visible
    }
    fn new(
        (owner, api, downloads): window::Source,
        origin: Option<window::Origin>,
        (w, cx): (&mut Window, &mut Context<Self>),
    ) -> Self {
        Self::watch_lifetime(w, cx);
        let address = Self::make_address(w, cx);
        let (events, rx) = async_channel::unbounded();
        let sender = Self::connect((api.clone(), origin.is_some()), events.clone(), cx);
        let host = window::WindowState::new(origin, w, cx);
        let download_items = downloads.items();
        if download_items
            .iter()
            .any(|item| item.status == crate::browser_downloads::Status::InProgress)
        {
            let _ = events.try_send(Notice::DownloadsChanged);
        }
        Self::listen(rx, w, cx);
        Self {
            owner,
            api,
            host,
            address,
            tab_scroll: ScrollHandle::new(),
            activity: Default::default(),
            tools: Default::default(),
            find: None,
            state: Default::default(),
            surface: None,
            closing: None,
            prompt: None,
            choosing: None,
            pages: HashMap::new(),
            pending: Default::default(),
            site_data: None,
            loading: Default::default(),
            initialized: false,
            link_url: None,
            creating: true,
            commands: sender,
            events,
            visible: true,
            window_visible: w.is_visible(),
            error: None,
            disconnected: false,
            downloads,
            download_items,
            download_polling: false,
        }
    }

    fn watch_lifetime(w: &mut Window, cx: &mut Context<Self>) {
        cx.on_release(|s: &mut Self, cx| s.tools.dismiss(cx)).detach();
        cx.observe_window_visibility(w, |s, state, _, cx| {
            let visible = state.is_visible();
            if s.window_visible == visible {
                return;
            }
            s.window_visible = visible;
            // 窗口收起时只调整本地网页资源，保留站点状态和后台任务。
            if s.visible && !s.state.full {
                s.set_tab_memory(s.state.active.as_ref(), visible, cx);
                s.show_active(visible && s.can_show(cx), cx);
            }
        })
        .detach();
    }

    fn make_address(w: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let address = cx.new(|cx| InputState::new(w, cx).placeholder("搜索或输入网址"));
        cx.subscribe_in(
            &address,
            w,
            |b: &mut Browser, field, event: &InputEvent, w, cx| match event {
                InputEvent::PressEnter { .. } => {
                    b.navigate(field.read(cx).value().to_string(), w, cx)
                }
                InputEvent::Focus => field.update(cx, |f, cx| f.select_all(w, cx)),
                _ => {}
            },
        )
        .detach();
        address
    }

    fn listen(rx: async_channel::Receiver<Notice>, w: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(w, async move |browser, cx| {
            while let Ok(event) = rx.recv().await {
                if browser
                    .update_in(cx, |b, w, cx| b.receive(event, w, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }
    fn request_tab(&mut self) {
        if self.creating || self.host.busy() || self.disconnected {
            return;
        }
        self.creating = true;
        self.send(json!({"action":"create"}));
    }

    fn send_page(&self, id: &str) {
        if let Some(t) = self.state.tabs.iter().find(|t| t.id == id) {
            self.send(json!({"action":"page","tab":id,"url":t.url,"title":t.title}));
        }
    }
    fn sync_address(&self, w: &mut Window, cx: &mut App) {
        let url = self
            .current()
            .map(|t| self.pending.get(&t.id).map_or(t.url.as_str(), |p| p.url.as_str()))
            .filter(|s| *s != "about:blank")
            .unwrap_or("");
        self.address
            .update(cx, |f, cx| f.set_value(url.to_owned(), w, cx));
    }
    pub(crate) fn show_active(&self, visible: bool, cx: &mut App) {
        if let Some(surface) = &self.surface {
            let shown = visible
                && self.visible
                && self.host.outgoing.is_none()
                && self.host.incoming.is_none();
            surface.update(cx, |s, cx| s.set_shown(shown, cx));
        }
        let active = self.current().filter(|t| t.url != "about:blank");
        for (id, web) in &self.pages {
            let show = visible
                && self.window_visible
                && self.visible
                && self.host.outgoing.is_none()
                && self.host.incoming.is_none()
                && !self.tools.covering()
                && active.is_some_and(|tab| &tab.id == id);
            if show || web.read(cx).visible() {
                web.update(cx, |page, _| if show { page.show() } else { page.hide() });
            }
        }
    }
    fn set_tab_memory(&self, tab: Option<&String>, active: bool, cx: &App) {
        if let Some(web) = tab.and_then(|id| self.pages.get(id)) {
            crate::web_mount::memory_target(web.read(cx), active && self.window_visible);
        }
    }
    pub(crate) fn set_open(&mut self, open: bool, w: &mut Window, cx: &mut Context<Self>) {
        if open != self.visible {
            self.set_tab_memory(self.state.active.as_ref(), open, cx);
        }
        self.visible = open;
        if !open {
            self.tools.dismiss(cx);
            self.find = None;
        }
        self.send(json!({"action":"visible","visible":open}));
        if !open || !self.state.full {
            self.show_active(open, cx);
        }
        if open {
            self.address.update(cx, |f, cx| f.focus(w, cx));
        }
        cx.notify();
    }
}
