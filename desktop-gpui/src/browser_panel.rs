use crate::{service::Service, workspace::Workspace};
use gpui_kit::{
    component::input::{InputEvent, InputState},
    *,
};
use gpui_webview::WebView;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
#[path = "browser_local_tabs.rs"]
mod local_tabs;
#[path = "browser_page.rs"]
mod page;
#[path = "browser_find.rs"]
mod find;
#[path = "browser_panel_view.rs"]
mod view;

#[derive(Clone, Deserialize)]
struct Tab {
    id: String,
    url: String,
    title: String,
}
#[derive(Default, Deserialize)]
struct Snapshot {
    tabs: Vec<Tab>,
    active: Option<String>,
    error: Option<String>,
}
enum Notice {
    Snapshot(Snapshot),
    Failed(String),
    Page(String, String),
    Title(String, String),
}
pub(crate) struct Browser {
    owner: WeakEntity<Workspace>,
    api: Service,
    address: Entity<InputState>,
    find: Option<Entity<InputState>>,
    state: Snapshot,
    pages: HashMap<String, Entity<WebView>>,
    pending: std::collections::HashSet<String>,
    commands: async_channel::Sender<Value>,
    events: async_channel::Sender<Notice>,
    visible: bool,
    error: Option<String>,
    disconnected: bool,
}
impl Workspace {
    pub(crate) fn set_browser_visibility(
        &mut self,
        visible: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut display = crate::display_preferences::Display::current(cx);
        display.hide_browser = !visible;
        display.persist()?;
        cx.set_global(display);
        if !visible {
            self.browser.take();
        }
        if let Some(aux) = &self.auxiliary {
            aux.read(cx).sync_browser_visibility(visible, cx);
        }
        cx.notify();
        Ok(())
    }
    pub(crate) fn toggle_browser(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_count > 0 || crate::display_preferences::Display::browser_hidden(cx) {
            return;
        }
        if let Some(browser) = &self.browser {
            browser.update(cx, |b, cx| b.set_open(!b.visible, w, cx));
        } else if let Some(api) = self.api.clone() {
            let owner = cx.weak_entity();
            self.browser = Some(cx.new(|cx| Browser::new(owner, api, w, cx)));
        }
        cx.notify();
    }
}
impl Browser {
    pub(crate) fn opened(&self) -> bool {
        self.visible
    }
    fn new(
        owner: WeakEntity<Workspace>,
        api: Service,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let address = cx.new(|cx| InputState::new(w, cx).placeholder("搜索或输入网址"));
        cx.subscribe_in(
            &address,
            w,
            |b: &mut Browser, field, event: &InputEvent, w, cx| {
                match event {
                    InputEvent::PressEnter { .. } => b.navigate(field.read(cx).value().to_string(), w, cx),
                    InputEvent::Focus => field.update(cx, |f, cx| f.select_all(w, cx)),
                    _ => {}
                }
            },
        )
        .detach();
        let (events, rx) = async_channel::unbounded();
        let sender = Self::connect(api.clone(), events.clone(), cx);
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
        Self {
            owner,
            api,
            address,
            find: None,
            state: Default::default(),
            pages: HashMap::new(),
            pending: Default::default(),
            commands: sender,
            events,
            visible: true,
            error: None,
            disconnected: false,
        }
    }
    fn connect(
        api: Service,
        events: async_channel::Sender<Notice>,
        cx: &App,
    ) -> async_channel::Sender<Value> {
        let (tx, rx) = async_channel::unbounded();
        let _ = tx.try_send(json!({"action":"create"}));
        cx.background_executor()
            .spawn(async move {
                let result = Self::serve(api, rx, &events).await;
                if let Err(error) = result {
                    let _ = events.send(Notice::Failed(error)).await;
                }
            })
            .detach();
        tx
    }
    async fn serve(
        api: Service,
        rx: async_channel::Receiver<Value>,
        events: &async_channel::Sender<Notice>,
    ) -> Result<(), String> {
        let Some(mut socket) = api.browser_socket()? else {
            return Self::local_tabs(rx, events).await;
        };
        while let Ok(command) = rx.recv().await {
            socket
                .send(tungstenite::Message::Text(command.to_string().into()))
                .map_err(|e| e.to_string())?;
            loop {
                let message = socket.read().map_err(|e| e.to_string())?;
                if message.is_close() {
                    return Err("浏览器服务连接已关闭".into());
                }
                if let tungstenite::Message::Text(text) = message {
                    let snapshot = serde_json::from_str(&text).map_err(|_| "浏览器状态无效")?;
                    if events.send(Notice::Snapshot(snapshot)).await.is_err() {
                        return Ok(());
                    }
                    break;
                }
            }
        }
        let _ = socket.close(None);
        Ok(())
    }
    fn send(&self, command: Value) {
        let _ = self.commands.try_send(command);
    }
    fn current(&self) -> Option<&Tab> {
        self.state
            .tabs
            .iter()
            .find(|t| Some(&t.id) == self.state.active.as_ref())
    }
    fn receive(&mut self, event: Notice, w: &mut Window, cx: &mut Context<Self>) {
        match event {
            Notice::Failed(error) => {
                self.error = Some(error);
                self.disconnected = true;
            }
            Notice::Snapshot(mut next) => {
                // 页面事件按宿主产生的顺序发送。较早请求的回执不能倒退正在显示的地址或标题。
                for tab in &mut next.tabs {
                    if let Some(local) = self.state.tabs.iter().find(|t| t.id == tab.id) {
                        tab.url.clone_from(&local.url);
                        tab.title.clone_from(&local.title);
                    }
                }
                let current = self.current().map(|t| (t.id.clone(), t.url.clone()));
                self.error = next.error.clone();
                self.pages
                    .retain(|id, _| next.tabs.iter().any(|t| &t.id == id));
                if self.state.active != next.active {
                    self.find = None;
                }
                self.state = next;
                if current != self.current().map(|t| (t.id.clone(), t.url.clone())) {
                    self.sync_address(w, cx);
                    self.show_active(self.visible, cx);
                }
            }
            Notice::Title(id, title) => {
                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == id) {
                    tab.title = title.clone();
                    self.send_page(&id);
                }
            }
            Notice::Page(id, url) => {
                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == id) {
                    tab.url = url;
                    self.send_page(&id);
                    if self.state.active.as_ref() == Some(&id) {
                        self.sync_address(w, cx);
                    }
                }
            }
        }
        cx.notify();
    }
    fn send_page(&self, id: &str) {
        if let Some(t) = self.state.tabs.iter().find(|t| t.id == id) {
            self.send(json!({"action":"page","tab":id,"url":t.url,"title":t.title}));
        }
    }
    fn sync_address(&self, w: &mut Window, cx: &mut App) {
        let url = self
            .current()
            .map(|t| t.url.as_str())
            .filter(|s| *s != "about:blank")
            .unwrap_or("");
        self.address
            .update(cx, |f, cx| f.set_value(url.to_owned(), w, cx));
    }
    pub(crate) fn show_active(&self, visible: bool, cx: &mut App) {
        for (id, web) in &self.pages {
            let show = visible && self.visible && self.state.active.as_ref() == Some(id);
            web.update(cx, |page, _| if show { page.show() } else { page.hide() });
        }
    }
    pub(crate) fn set_open(&mut self, open: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.visible = open;
        if !open {
            self.find = None;
        }
        self.show_active(open, cx);
        self.send(json!({"action":"visible","visible":open}));
        if open {
            self.address.update(cx, |f, cx| f.focus(w, cx));
        }
        cx.notify();
    }
}
