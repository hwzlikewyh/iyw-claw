use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::oneshot;
use tokio::time::{timeout_at, Instant};

use super::{BrowserError, CdpObserverHandle, CdpRequest};
use crate::browser::cdp_errors::{timeout, unavailable};

const COMMAND_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) enum Destination {
    Session(Option<String>),
    #[cfg(all(feature = "server-runtime", not(feature = "tauri-runtime")))]
    Target(String),
}

impl Destination {
    pub(super) fn resolve<'a>(
        &'a self,
        _sessions: &'a std::collections::HashMap<String, String>,
    ) -> Option<Option<&'a String>> {
        match self {
            Self::Session(id) => Some(id.as_ref()),
            #[cfg(all(feature = "server-runtime", not(feature = "tauri-runtime")))]
            Self::Target(target) => _sessions
                .iter()
                .find(|(_, id)| *id == target)
                .map(|(session, _)| Some(session)),
        }
    }
}

impl CdpObserverHandle {
    pub async fn stop(&self) {
        self.cancellation.cancel();
        if let Some(mut task) = self.task.lock().await.take() {
            if tokio::time::timeout(super::OBSERVER_CLOSE_TIMEOUT, &mut task)
                .await
                .is_err()
            {
                tracing::warn!(target: "iyw_claw_browser",
                    "Browser event observer stop timed out; aborting the observer task");
                task.abort();
                let _ = task.await;
            }
        }
    }

    pub async fn call(
        &self,
        method: &str,
        params: Value,
        session_id: Option<String>,
    ) -> Result<Value, BrowserError> {
        self.send_command(method, params, Destination::Session(session_id))
            .await
    }

    #[cfg(all(feature = "server-runtime", not(feature = "tauri-runtime")))]
    pub(in crate::browser) async fn page_title(
        &self,
        target: String,
    ) -> Result<Value, BrowserError> {
        self.send_command(
            "Runtime.evaluate",
            json!({
                "expression":"document.title.slice(0, 512)", "returnByValue":true, "silent":true
            }),
            Destination::Target(target),
        )
        .await
    }

    #[cfg(all(feature = "server-runtime", not(feature = "tauri-runtime")))]
    pub(in crate::browser) async fn set_viewport(
        &self,
        target: String,
        metrics: Value,
    ) -> Result<Value, BrowserError> {
        self.send_command(
            "Emulation.setDeviceMetricsOverride",
            metrics,
            Destination::Target(target),
        )
        .await
    }

    async fn send_command(
        &self,
        method: &str,
        params: Value,
        destination: Destination,
    ) -> Result<Value, BrowserError> {
        let (response, result) = oneshot::channel();
        let deadline = Instant::now() + COMMAND_TIMEOUT;
        let permit = timeout_at(deadline, self.commands.reserve())
            .await
            .map_err(|_| timeout())?
            .map_err(|_| unavailable())?;
        permit.send(CdpRequest {
            method: method.to_string(),
            params,
            destination,
            response,
        });
        timeout_at(deadline, result)
            .await
            .map_err(|_| timeout().effect_may_have_occurred(true).retryable(false))?
            .map_err(|_| unavailable().effect_may_have_occurred(true))?
    }
}

pub(super) fn command_message(
    id: u64,
    request: &CdpRequest,
    sessions: &std::collections::HashMap<String, String>,
) -> Option<Value> {
    let mut message = json!({
        "id": id,
        "method": request.method,
        "params": request.params,
    });
    if let Some(session_id) = request.destination.resolve(sessions)? {
        message["sessionId"] = Value::String(session_id.clone());
    }
    Some(message)
}
