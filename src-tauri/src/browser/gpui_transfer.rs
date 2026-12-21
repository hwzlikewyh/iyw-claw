use super::{json, BrowserHostKind, Host, Value};

impl Host {
    pub(super) async fn register_empty(&mut self, detached: bool) -> Result<(), String> {
        let kind = if detached {
            BrowserHostKind::Detached
        } else {
            BrowserHostKind::Docked
        };
        let mut state = self.manager.state.write().await;
        if let Some(current) = state.hosts.get(&self.id) {
            if current.kind == kind {
                return Ok(());
            }
            if !current.tab_order.is_empty() {
                return Err("请先移出窗口中的标签".into());
            }
        }
        let label = format!("gpui-{}", uuid::Uuid::new_v4());
        let next = state.register_host(label, kind).map_err(|e| e.message)?.0;
        state.unregister_host(&self.id);
        self.id = next;
        Ok(())
    }

    pub(super) async fn transfer(&self, route: (&str, &str, usize), painted: (u64, u64)) -> Value {
        let result = self.move_view(route, painted).await;
        let mut snapshot = self.snapshot().await;
        match result {
            Ok(()) => snapshot["moved"] = json!(route.0),
            Err(message) => {
                tracing::warn!("GPUI browser tab handoff did not complete");
                snapshot["moveError"] = json!(message);
            }
        }
        snapshot
    }

    async fn move_view(
        &self,
        (tab, destination, index): (&str, &str, usize),
        (generation, frame): (u64, u64),
    ) -> Result<(), String> {
        self.manager
            .ensure_managed_browser_enabled()
            .map_err(|e| e.message)?;
        let _guard = self.manager.tab_open_lock.lock().await;
        self.manager
            .agent_turn_leases
            .ensure_claimable(tab)
            .await
            .map_err(|e| e.message)?;
        let mut state = self.manager.state.write().await;
        let page = state.tabs.get(tab).ok_or("浏览器标签已关闭")?;
        if page.tab_generation != generation || frame == 0 {
            return Err("网页已变化，请重新移动标签。".into());
        }
        if !state
            .hosts
            .get(destination)
            .is_some_and(|h| h.window_label.starts_with("gpui-"))
        {
            return Err("目标浏览器窗口已关闭".into());
        }
        // 目的窗口绘制原有画面后才移交所有权，同一把写锁内确认并提交。
        let claim = state
            .begin_view_claim(tab, Some(self.id.clone()), destination.to_owned(), index)
            .map_err(|e| e.message)?;
        let id = &claim.claim_id;
        let expected = &claim.generations;
        let result = state
            .acknowledge_view_claim(id, expected, frame)
            .and_then(|_| state.commit_view_claim(id, expected));
        if let Err(error) = result {
            let _ = state.abort_view_claim(id, expected);
            return Err(error.message);
        }
        if state.host_tab_ids(&self.id).is_empty() {
            state.unregister_host(&self.id);
        }
        drop(state);
        self.manager.streams.close_tab(tab).await;
        self.manager
            .cancel_window_open_requests(vec![tab.to_owned()])
            .await;
        Ok(())
    }
}
