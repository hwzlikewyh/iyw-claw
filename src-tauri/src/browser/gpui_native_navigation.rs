use super::request::NativeRequest;
use super::{unavailable, BrowserError, BrowserSessionManager};
use crate::browser::{records::RuntimeStartDecision, BrowserStateSnapshot};
use serde_json::{json, Value};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const WAIT: Duration = Duration::from_secs(30);

impl BrowserSessionManager {
    pub(in crate::browser) async fn prepare_gpui_host(
        &self,
        cancel: CancellationToken,
    ) -> Result<(), BrowserError> {
        let light = {
            let _guard = self.tab_open_lock.lock().await;
            self.apply_selected_capability().await
        };
        if light && !self.state.read().await.hosts.values().any(|h| h.visible) {
            self.native
                .request(NativeRequest::new("", "ensure", Value::Null).within(WAIT, cancel))
                .await?;
        }
        Ok(())
    }

    pub(in crate::browser) async fn create_native_tab(
        &self,
        url: String,
        host_id: Option<String>,
        cancel: CancellationToken,
    ) -> Result<(BrowserStateSnapshot, String), BrowserError> {
        let host = host_id.ok_or_else(unavailable)?;
        if let Some(governor) = &self.resource_governor {
            governor.guard_new_tab()?;
        }
        if let RuntimeStartDecision::Start(ticket) = self.begin_runtime_start().await? {
            self.complete_runtime_start(&ticket).await?;
        }
        let blank = "about:blank".to_owned();
        let ticket = self.reserve_tab(blank.clone(), Some(host.clone())).await?;
        let id = ticket.tab_id.clone();
        if let Err(e) = self
            .commit_tab_live(&ticket, id.clone(), String::new(), blank)
            .await
        {
            let _ = self.rollback_tab(&ticket).await;
            return Err(e);
        }
        let result = self
            .run_native_navigation(&id, &["open", &url], cancel)
            .await;
        if result.is_err() {
            if let Ok(close) = self.begin_tab_close(&id).await {
                let _ = self.finish_tab_close(&close).await;
            }
            let _ = self.native.refresh().await;
        }
        result.map(|state| (state, id))
    }

    pub(in crate::browser) async fn run_native_navigation(
        &self,
        id: &str,
        args: &[&str],
        cancel: CancellationToken,
    ) -> Result<BrowserStateSnapshot, BrowserError> {
        let ticket = self.state.write().await.begin_tab_navigation(id)?;
        let url = args.get(1).copied().unwrap_or("about:blank");
        let action = match args.first().copied() {
            Some("open") => "navigate",
            other => other.unwrap_or(""),
        };
        let request =
            NativeRequest::new(id, action, json!({"url":url})).within(WAIT, cancel.clone());
        let result = match self.native.request(request).await {
            Ok(_) => self.native.wait_loaded(id, url, cancel).await,
            Err(e) => Err(e),
        };
        match result {
            Ok(page) => {
                let title = page["title"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .take(512)
                    .collect();
                let actual = page["url"].as_str().unwrap_or(url).to_owned();
                self.state
                    .write()
                    .await
                    .finish_tab_navigation(&ticket, title, actual)?;
                Ok(self.snapshot().await)
            }
            Err(e) => {
                let _ = self.state.write().await.fail_tab_navigation(&ticket);
                Err(e)
            }
        }
    }
}
