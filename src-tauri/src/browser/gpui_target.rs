use super::{json, Host};
use std::time::Duration;

const TITLE_TIMEOUT: Duration = Duration::from_millis(150);
const TITLE_LIMIT: usize = 512;

impl Host {
    async fn active_target(&self, tab: &str) -> Option<(String, u64)> {
        let state = self.manager.state.read().await;
        let host = state.hosts.get(&self.id)?;
        if !host.visible || host.active_tab_id.as_deref() != Some(tab) {
            return None;
        }
        let page = state.tabs.get(tab)?;
        if page.host_id.as_ref() != Some(&self.id) {
            return None;
        }
        Some((page.target_id.clone()?, page.document_epoch))
    }

    // 只切换宿主记录无法唤醒 Chromium 后台标签，网页有变化时仍会停在旧帧。
    pub(super) async fn focus_page(&self, tab: &str) -> Result<(), String> {
        self.manager
            .ensure_managed_browser_enabled()
            .map_err(|e| e.message)?;
        let (target, _) = self.active_target(tab).await.ok_or("浏览器标签已切换")?;
        self.manager
            .cdp_call("Target.activateTarget", json!({"targetId":target}), None)
            .await
            .map(|_| ())
            .map_err(|e| e.message)
    }

    pub(super) async fn sync_title(&self, tab: &str) {
        let Some((target, epoch)) = self.active_target(tab).await else {
            return;
        };
        if self
            .manager
            .state
            .read()
            .await
            .dialogs
            .values()
            .any(|d| d.tab_id == tab)
        {
            return;
        }
        let Some(observer) = self.manager.observer.lock().await.clone() else {
            return;
        };
        let read = observer.page_title(target.clone());
        let Ok(Ok(value)) = tokio::time::timeout(TITLE_TIMEOUT, read).await else {
            return;
        };
        let Some(title) = value.pointer("/result/value").and_then(|v| v.as_str()) else {
            return;
        };
        let mut state = self.manager.state.write().await;
        let Some(page) = state.tabs.get_mut(tab) else {
            return;
        };
        if page.document_epoch == epoch
            && page.target_id.as_ref() == Some(&target)
            && page.title != title
            && !title.is_empty()
        {
            page.title = title.chars().take(TITLE_LIMIT).collect();
        }
    }
}
