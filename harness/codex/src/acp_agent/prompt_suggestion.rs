//! 使用原生 thread/sample 预测下一条输入；不创建侧问或修改父会话历史。
use crate::UpstreamEvent;
use codex_app_server_client::InProcessAppServerRequestHandle;
use codex_app_server_protocol::ClientRequest;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::task::JoinHandle;

const MAX_SUGGESTION_BYTES: usize = 4096;
const PROMPT: &str = "Predict one short message this user is likely to type next, based on their recent messages and the latest assistant response. Write only that message in the user's voice and language. Do not answer the assistant or continue the task. Do not use tools, headings, quotes, or explanations. If no natural next message is evident, return no text.";

#[derive(Default)]
pub(super) struct PromptSuggestion {
    last_turn: Option<(String, String)>,
    request: Option<(InProcessAppServerRequestHandle, String)>,
    task: Option<JoinHandle<Result<(String, Option<String>), String>>>,
}

impl PromptSuggestion {
    pub fn observe(
        &mut self,
        event: &UpstreamEvent,
        parent: Option<&str>,
        handle: InProcessAppServerRequestHandle,
    ) {
        let UpstreamEvent::ServerNotification { method, params } = event else {
            return;
        };
        let Some(parent) = parent.filter(|id| params["threadId"].as_str() == Some(*id)) else {
            return;
        };
        if method == "turn/started" {
            self.cancel();
            return;
        }
        if method != "turn/completed" || params["turn"]["status"] != "completed" {
            return;
        }
        let Some(turn) = params["turn"]["id"].as_str() else {
            return;
        };
        let key = (parent.to_owned(), turn.to_owned());
        if self.last_turn.as_ref() == Some(&key) {
            return;
        }
        self.cancel();
        self.last_turn = Some(key.clone());
        self.start(handle, key);
    }

    fn start(&mut self, handle: InProcessAppServerRequestHandle, key: (String, String)) {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let id = format!(
            "iyw-prompt-suggestion-{}",
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        );
        eprintln!("[星河][suggestion] request={id} state=started");
        self.request = Some((handle.clone(), id.clone()));
        self.task = Some(tokio::spawn(sample(handle, id, key)));
    }
}

async fn sample(
    handle: InProcessAppServerRequestHandle,
    id: String,
    key: (String, String),
) -> Result<(String, Option<String>), String> {
    let result = call(
        &handle,
        (&id, "thread/sample"),
        json!({
            "threadId": key.0, "expectedTurnId": key.1,
            "prompt": PROMPT, "disableMcp": true, "interruptOnCancel": true,
        }),
    )
    .await?;
    if result["sourceTurnId"].as_str() != Some(key.1.as_str()) {
        return Err("Native suggestion source turn changed".into());
    }
    let text = result["text"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty() && text.len() <= MAX_SUGGESTION_BYTES)
        .map(str::to_owned);
    eprintln!(
        "[星河][suggestion] request={id} state=completed available={}",
        text.is_some()
    );
    Ok((key.0, text))
}

impl PromptSuggestion {
    pub async fn finished(&mut self) -> Option<(String, Option<String>)> {
        let result = match self.task.as_mut() {
            Some(task) => task.await,
            None => return std::future::pending().await,
        };
        self.task = None;
        self.request = None;
        match result {
            Ok(Ok(value)) => Some(value),
            Ok(Err(error)) => {
                eprintln!(
                    "[星河][suggestion] state=unavailable detail={}",
                    crate::diagnostics::safe_detail(&error)
                );
                None
            }
            Err(_) => None,
        }
    }

    pub fn cancel(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        let Some((handle, id)) = self.request.take() else {
            return;
        };
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let result = call(
                    &handle,
                    (&format!("{id}-cancel"), "thread/sample/cancel"),
                    json!({"requestId": id}),
                )
                .await;
                if result.is_err() {
                    eprintln!("[星河][suggestion] cancellation was not acknowledged");
                }
            });
        }
    }
}

impl Drop for PromptSuggestion {
    fn drop(&mut self) {
        self.cancel();
    }
}

async fn call(
    handle: &InProcessAppServerRequestHandle,
    (id, method): (&str, &str),
    params: Value,
) -> Result<Value, String> {
    let request: ClientRequest =
        serde_json::from_value(json!({"id": id, "method": method, "params": params}))
            .map_err(|error| error.to_string())?;
    handle
        .request(request)
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.message)
}
