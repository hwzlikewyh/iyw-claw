use super::{Host, Request, RuntimeStartDecision};
use crate::browser::{stream_input::BrowserInputEvent, BrowserGenerations, BrowserHostKind};

impl Host {
    pub(super) async fn create(&mut self) -> Result<(), String> {
        let manager = self.manager.clone();
        manager
            .ensure_managed_browser_enabled()
            .map_err(|e| e.message)?;
        let _guard = manager.tab_open_lock.lock().await;
        self.ensure_host().await?;
        let id = if manager.apply_selected_capability().await {
            self.create_light().await?
        } else {
            let cancel = manager.shutdown_cancellation().await;
            let result = manager
                .create_browser_tab_with_id_unlocked(
                    "about:blank".into(),
                    Some(self.id.clone()),
                    cancel,
                )
                .await
                .map_err(|e| e.message)?;
            result.1
        };
        self.activate(&id).await
    }

    async fn ensure_host(&mut self) -> Result<(), String> {
        let mut state = self.manager.state.write().await;
        if !state.hosts.contains_key(&self.id) {
            let label = format!("gpui-{}", uuid::Uuid::new_v4());
            self.id = state
                .register_host(label, BrowserHostKind::Docked)
                .map_err(|e| e.message)?
                .0;
        }
        Ok(())
    }

    async fn create_light(&self) -> Result<String, String> {
        self.manager.native.prepare_webview().await;
        {
            let mut state = self.manager.state.write().await;
            if let RuntimeStartDecision::Start(ticket) =
                state.begin_runtime_start().map_err(|e| e.message)?
            {
                state
                    .complete_runtime_start(&ticket)
                    .map_err(|e| e.message)?;
            }
        }
        let url = "about:blank".to_owned();
        let ticket = self
            .manager
            .reserve_tab(url.clone(), Some(self.id.clone()))
            .await
            .map_err(|e| e.message)?;
        if let Err(e) = self
            .manager
            .commit_tab_live(&ticket, ticket.tab_id.clone(), String::new(), url)
            .await
        {
            let _ = self.manager.rollback_tab(&ticket).await;
            return Err(e.message);
        }
        Ok(ticket.tab_id)
    }

    pub(super) async fn record_page(
        &self,
        id: &str,
        url: String,
        title: String,
    ) -> Result<(), String> {
        if !self.manager.is_native_browser().await {
            return Err("当前标签由完整内核管理".into());
        }
        if url != "about:blank"
            && !reqwest::Url::parse(&url).is_ok_and(|u| matches!(u.scheme(), "https" | "http"))
        {
            return Err("网址无效".into());
        }
        let mut state = self.manager.state.write().await;
        // Agent 导航持有自己的票据，页面事件不能在中途推进同一个标签的代次。
        if state
            .tabs
            .get(id)
            .is_some_and(|t| t.status == crate::browser::BrowserTabStatus::Navigating)
        {
            return Ok(());
        }
        let ticket = state.begin_tab_navigation(id).map_err(|e| e.message)?;
        state
            .finish_tab_navigation(&ticket, title.chars().take(512).collect(), url)
            .map_err(|e| e.message)
    }

    pub(super) async fn close_owned(&self, id: &str) -> Result<(), String> {
        if !self.manager.is_native_browser().await {
            return self
                .manager
                .close_browser_tab(id)
                .await
                .map(|_| ())
                .map_err(|e| e.message);
        }
        self.manager.native.snapshot_webview(id).await;
        let ticket = self
            .manager
            .begin_tab_close(id)
            .await
            .map_err(|e| e.message)?;
        self.manager
            .finish_tab_close(&ticket)
            .await
            .map_err(|e| e.message)
    }

    pub(super) async fn close_tab(&mut self, id: &str) -> Result<(), String> {
        self.close_owned(id).await?;
        let empty = {
            let mut state = self.manager.state.write().await;
            let empty = state.host_tab_ids(&self.id).is_empty();
            if empty {
                state.unregister_host(&self.id);
            }
            empty
        };
        if empty {
            self.manager
                .stop_browser_runtime_if_idle("gpui_last_tab")
                .await;
        }
        Ok(())
    }

    pub(super) async fn active_generations(&self, tab: &str) -> Result<BrowserGenerations, String> {
        let state = self.manager.state.read().await;
        let active = state
            .hosts
            .get(&self.id)
            .filter(|h| h.visible)
            .and_then(|h| h.active_tab_id.as_deref());
        let page = state
            .tabs
            .get(tab)
            .filter(|t| t.host_id.as_deref() == Some(&self.id));
        page.filter(|_| active == Some(tab))
            .map(|t| t.snapshot(&state.runtime).generations)
            .ok_or_else(|| "浏览器标签已切换".to_owned())
    }

    async fn input(
        &self,
        tab: String,
        id: String,
        events: Vec<BrowserInputEvent>,
    ) -> Result<(), String> {
        let generations = self.active_generations(&tab).await?;
        if self
            .manager
            .streams
            .tab_id(&id, &generations)
            .await
            .map_err(|e| e.message)?
            != tab
        {
            return Err("输入所属标签已切换".into());
        }
        self.manager
            .send_browser_input(&id, generations, events)
            .await
            .map_err(|e| e.message)
    }

    pub(super) async fn full_command(&self, action: Request) -> Result<(), String> {
        let manager = &self.manager;
        manager
            .ensure_managed_browser_enabled()
            .map_err(|e| e.message)?;
        if manager.is_native_browser().await {
            return Err("该操作需要完整浏览器".into());
        }
        let result = match action {
            Request::Input { tab, id, events } => return self.input(tab, id, events).await,
            Request::Resize {
                tab,
                width,
                height,
                scale,
            } => return self.resize(&tab, (width, height, scale)).await,
            Request::Navigate { tab, url } if self.owns(&tab).await => {
                manager.navigate_browser_tab(&tab, url).await
            }
            Request::Back { tab } if self.owns(&tab).await => manager.browser_back(&tab).await,
            Request::Forward { tab } if self.owns(&tab).await => {
                manager.browser_forward(&tab).await
            }
            Request::Reload { tab } if self.owns(&tab).await => {
                manager.reload_browser_tab(&tab).await
            }
            _ => return Err("标签已关闭".into()),
        };
        result.map(|_| ()).map_err(|e| e.message)
    }
}

impl Host {
    async fn resize(
        &self,
        tab: &str,
        (width, height, scale): (u32, u32, f64),
    ) -> Result<(), String> {
        crate::browser::tab_actions::validate_viewport(width, height, scale)
            .map_err(|e| e.message)?;
        let expected = self.active_generations(tab).await?;
        let target = {
            let state = self.manager.state.read().await;
            let page = state.tabs.get(tab).ok_or("浏览器标签已关闭")?;
            let actual = page.snapshot(&state.runtime).generations;
            crate::browser::frame_protocol::ensure_frame_generations(&actual, &expected)
                .map_err(|e| e.message)?;
            page.target_id.clone().ok_or("浏览器标签尚未就绪")?
        };
        // 控制器的全局 viewport 会改变另一个标签的画面，仅修改当前目标的设备尺寸。
        let observer = self
            .manager
            .observer
            .lock()
            .await
            .clone()
            .ok_or("浏览器尚未连接")?;
        let metrics = serde_json::json!({
            "width":width, "height":height, "deviceScaleFactor":scale, "mobile":false
        });
        observer
            .set_viewport(target, metrics)
            .await
            .map(|_| ())
            .map_err(|e| e.message)
    }
}
