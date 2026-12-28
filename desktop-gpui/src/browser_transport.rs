use super::*;

impl Browser {
    pub(super) fn connect(
        (api, popout): (Service, bool),
        events: async_channel::Sender<Notice>,
        cx: &App,
    ) -> async_channel::Sender<Value> {
        let (tx, rx) = async_channel::unbounded();
        cx.background_executor()
            .spawn(async move {
                let result = Self::serve((api, popout), rx, &events).await;
                if let Err(error) = result {
                    let _ = events.send(Notice::Failed(error)).await;
                }
            })
            .detach();
        tx
    }
    async fn serve(
        (api, popout): (Service, bool),
        rx: async_channel::Receiver<Value>,
        events: &async_channel::Sender<Notice>,
    ) -> Result<(), String> {
        let Some(mut socket) = api.browser_socket("browser_workspace_host")? else {
            return Self::local_tabs(rx, events).await;
        };
        let open = if popout {
            json!({"action":"register","detached":true})
        } else {
            json!({"action":"create"})
        };
        let initial = Self::exchange(&mut socket, &open)?;
        if initial.legacy_create_conflict() {
            // 旧宿主已经创建了标签，但后续激活、切换都会使用过期代次。
            eprintln!("浏览器宿主使用旧标签协议，当前窗口使用本地标签");
            let _ = socket.close(None);
            drop(socket);
            return Self::local_tabs(rx, events).await;
        }
        if events.send(Notice::Snapshot(initial)).await.is_ok() {
            while let Ok(command) = rx.recv().await {
                let mut snapshot = Self::exchange(&mut socket, &command)?;
                // 较早的工作树服务不识别独立窗口激活提示，保留当前页和帧订阅。
                if command["action"] == "focus" {
                    continue;
                }
                if matches!(command["action"].as_str(), Some("resize" | "input")) {
                    if let Some(error) = snapshot.error.take() {
                        let _ = events.send(Notice::StreamIssue(command, error)).await;
                        continue;
                    }
                }
                if snapshot.ack {
                    continue;
                }
                if events.send(Notice::Snapshot(snapshot)).await.is_err() {
                    break;
                }
            }
        }
        let _ = socket.close(None);
        Ok(())
    }
    fn exchange(
        socket: &mut tungstenite::WebSocket<std::net::TcpStream>,
        command: &Value,
    ) -> Result<Snapshot, String> {
        socket
            .send(tungstenite::Message::Text(command.to_string().into()))
            .map_err(|e| e.to_string())?;
        loop {
            match socket.read().map_err(|e| e.to_string())? {
                tungstenite::Message::Text(text) => {
                    return serde_json::from_str(&text).map_err(|_| "浏览器状态无效".into())
                }
                tungstenite::Message::Close(_) => return Err("浏览器服务连接已关闭".into()),
                _ => continue,
            }
        }
    }
    pub(super) fn send(&self, command: Value) {
        let _ = self.commands.try_send(command);
    }
    pub(super) fn current(&self) -> Option<&Tab> {
        self.state
            .tabs
            .iter()
            .find(|t| Some(&t.id) == self.state.active.as_ref())
    }
    pub(super) fn receive(&mut self, event: Notice, w: &mut Window, cx: &mut Context<Self>) {
        match event {
            Notice::Activity(tab, find) => {
                self.webview_event((&tab, find), w, cx);
                return;
            }
            Notice::StreamIssue(command, reason) => {
                if let Some(surface) = &self.surface {
                    surface.update(cx, |s, cx| s.rejected(&command, reason, cx));
                }
            }
            Notice::Failed(error) => {
                if self.host.busy() {
                    self.transfer_failed(w, cx);
                }
                self.closing = None;
                self.surface = None;
                self.error = Some(error);
                self.disconnected = true;
                self.tools.dismiss(cx);
            }
            Notice::DownloadsChanged => {
                self.download_items = self.downloads.items();
                self.poll_downloads(w, cx);
            }
            Notice::FrameState(epoch, next) => {
                if self
                    .surface
                    .as_ref()
                    .is_some_and(|s| s.read(cx).epoch() == epoch)
                {
                    self.receive(Notice::Snapshot(next), w, cx);
                }
                return;
            }
            Notice::Snapshot(next) => {
                self.replace_state(next, w, cx);
            }
            Notice::Title(id, title) => {
                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == id) {
                    tab.title = title.clone();
                    self.send_page(&id);
                }
            }
            Notice::Page(id, url) => self.page_loaded((id, url), w, cx),
        }
        cx.notify();
    }

    fn page_loaded(&mut self, (id, url): (String, String), w: &mut Window, cx: &mut Context<Self>) {
        if url == "about:blank" && self.pending.contains_key(&id) {
            return;
        }
        self.loading.remove(&id);
        let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        tab.url = url;
        tab.generation = tab.generation.wrapping_add(1);
        self.send_page(&id);
        if self.state.active.as_ref() == Some(&id) {
            self.sync_address(w, cx);
            self.update_tools(None, w, cx);
            self.show_active(self.can_show(cx), cx);
        }
    }

    pub(super) fn can_show(&self, cx: &App) -> bool {
        self.visible
            && self
                .owner
                .upgrade()
                .is_some_and(|s| s.read(cx).dialog_count == 0)
    }

    fn replace_state(&mut self, mut next: Snapshot, w: &mut Window, cx: &mut Context<Self>) {
        if self.host.detached()
            && !self.host.busy()
            && !self.state.tabs.is_empty()
            && next.tabs.is_empty()
            && next.error.is_none()
        {
            self.peer(cx).close(cx);
        }
        self.finish_move(&next, w, cx);
        self.initialize_snapshot(&mut next);
        let current = self.current().map(|t| (t.id.clone(), t.url.clone()));
        self.sync_tabs(&next, cx);
        let reply = next.reply.take();
        self.state = next;
        self.host_ready(cx);
        self.update_tools(reply, w, cx);
        self.sync_prompts(w, cx);
        self.sync_surface(w, cx);
        if self.state.full {
            self.show_active(self.can_show(cx), cx);
        }
        if self.state.active.is_some() {
            if let Some(url) = self.link_url.take() {
                self.navigate(url, w, cx);
            }
        }
        if current != self.current().map(|t| (t.id.clone(), t.url.clone())) {
            self.sync_address(w, cx);
            if !self.state.full {
                self.show_active(self.can_show(cx), cx);
            }
        }
    }

    fn initialize_snapshot(&mut self, next: &mut Snapshot) {
        if !self.initialized || next.tabs.len() > self.state.tabs.len() || next.error.is_some() {
            self.creating = false;
        }
        self.initialized = true;
        if next.error.is_some()
            || self
                .closing
                .as_ref()
                .is_some_and(|id| !next.tabs.iter().any(|t| &t.id == id))
        {
            self.closing = None;
        }
        // 页面事件按宿主产生的顺序发送。较早请求的回执不能倒退正在显示的地址或标题。
        for tab in &mut next.tabs {
            tab.host_generation = tab.generation;
            if next.full {
                continue;
            }
            if let Some(local) = self.state.tabs.iter().find(|t| t.id == tab.id) {
                tab.url.clone_from(&local.url);
                tab.title.clone_from(&local.title);
                tab.generation = local.generation;
            }
        }
    }

    fn sync_tabs(&mut self, next: &Snapshot, cx: &mut Context<Self>) {
        self.error = next.error.clone();
        if next.full {
            self.site_data = None;
            self.pages.clear();
        }
        self.pages
            .retain(|id, _| next.tabs.iter().any(|t| &t.id == id));
        if self.state.active != next.active {
            if let Some(index) = next
                .tabs
                .iter()
                .position(|t| Some(&t.id) == next.active.as_ref())
            {
                self.tab_scroll.scroll_to_item(index);
            }
            self.find = None;
            if self.visible {
                self.set_tab_memory(self.state.active.as_ref(), false, cx);
                self.set_tab_memory(next.active.as_ref(), true, cx);
            }
        }
        if !next.downloads.is_empty() {
            self.downloads.merge_remote(&next.downloads);
            self.download_items = self.downloads.items();
        }
        self.pending
            .retain(|id, _| !next.full && next.tabs.iter().any(|tab| tab.id == *id));
        self.loading
            .retain(|id| !next.full && next.tabs.iter().any(|tab| tab.id == *id));
        self.host
            .relays
            .retain(|id, _| next.tabs.iter().any(|t| &t.id == id));
    }
}
