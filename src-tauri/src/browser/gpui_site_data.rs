use super::{full_cookies, NativeBrowser, NativeRequest};
use crate::browser::BrowserEngineKind;
use serde_json::{json, Value};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const TRANSFER_TIMEOUT: Duration = Duration::from_secs(4);
const MAX_TRANSFER: usize = 8 * 1024 * 1024;

impl NativeBrowser {
    pub(in crate::browser) async fn store_cookie_transfer(
        &self,
        source: BrowserEngineKind,
        value: &Value,
    ) {
        let Some(cookies) = value["cookies"].as_array() else {
            return;
        };
        if cookies.is_empty() || value.to_string().len() > MAX_TRANSFER {
            self.cookie_transfer.lock().await.take();
            return;
        }
        *self.cookie_transfer.lock().await = Some((source, cookies.clone()));
    }

    pub(in crate::browser) async fn snapshot_webview(&self, id: &str) {
        let request = NativeRequest::new(id, "site_snapshot", Value::Null)
            .within(TRANSFER_TIMEOUT, CancellationToken::new());
        if let Ok(snapshot) = self.request(request).await {
            self.store_cookie_transfer(BrowserEngineKind::Webview, &snapshot)
                .await;
        }
    }

    pub(in crate::browser) async fn prepare_webview(&self) {
        let mut transfer = self.cookie_transfer.lock().await;
        let Some((BrowserEngineKind::Chromix, data)) = transfer.as_ref() else {
            return;
        };
        let values = full_cookies::full_cookie_values(data);
        let request = NativeRequest::new("", "site_restore", json!({"cookies":values}))
            .within(TRANSFER_TIMEOUT, CancellationToken::new());
        if self.request(request).await.is_ok() {
            transfer.take();
        } else {
            tracing::warn!("GPUI browser site data transfer was not accepted");
        }
    }
}
