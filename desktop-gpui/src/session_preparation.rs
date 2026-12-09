use crate::{service::Service, workspace::Workspace};
use gpui_kit::*;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const START_DELAY: Duration = Duration::from_millis(150);
const LIFETIME: Duration = Duration::from_secs(110);

pub(crate) struct Preparation {
    request: Value,
    created: Instant,
    ready: Arc<AtomicBool>,
    task: Task<Option<Lease>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Handle {
    id: String,
}

pub(crate) struct Lease {
    handle: Handle,
    api: Service,
    executor: BackgroundExecutor,
}

impl Lease {
    pub(crate) fn reserve_workspace(&self) -> Option<String> {
        self.api
            .call(
                "acp_reserve_prepared_workspace",
                json!({
                    "preparationId": self.handle.id,
                }),
            )
            .ok()
            .flatten()
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        let api = self.api.clone();
        let id = self.handle.id.clone();
        // 后端只取消未领取的预备资源，不会取消已进入对话的 Agent。
        self.executor
            .spawn(async move {
                let _ =
                    api.call::<Value>("acp_cancel_prepared_session", json!({"preparationId":id}));
            })
            .detach();
    }
}

impl Workspace {
    pub(crate) fn prepare_session(&mut self, cx: &mut Context<Self>) {
        if !self.visible
            || !self.home.account.profile.logged_in
            || self.pending
            || self.busy
            || self.streaming
        {
            return;
        }
        let Some(request) = self.preparation_request(cx) else {
            self.preparation = None;
            return;
        };
        if self
            .preparation
            .as_ref()
            .is_some_and(|p| p.request == request && p.created.elapsed() < LIFETIME)
        {
            return;
        }
        self.preparation = None;
        let Some(api) = self.api.clone() else { return };
        self.preparation = Some(Preparation::start(request, api, cx));
    }

    pub(crate) fn take_preparation(&mut self, cx: &App) -> Option<Preparation> {
        let request = self.preparation_request(cx);
        let prepared = self.preparation.take()?;
        if request.as_ref() != Some(&prepared.request)
            || prepared.created.elapsed() >= LIFETIME
        {
            return None;
        }
        Some(prepared)
    }

    fn preparation_request(&self, cx: &App) -> Option<Value> {
        if self.connection.is_some() {
            return None;
        }
        let agent = self
            .selected
            .as_ref()
            .map_or(self.agent.as_str(), |s| s.agent_type.as_str());
        if !matches!(agent, "codex" | "claude_code") {
            return None;
        }
        let choice = self.connect_selection(cx);
        let mut values = choice.values;
        values.insert("__iyw_response_style".into(), choice.connect_response_style);
        let project = self
            .project
            .as_ref()
            .filter(|_| !self.home.independent || self.selected.is_some());
        let resumed = self.selected.as_ref().filter(|s| s.external_id.is_some());
        Some(json!({
            "agentType":agent,
            "workingDir":project.map(|p| p.path.as_str()),
            "sessionId":resumed.and_then(|s| s.external_id.as_deref()),
            "conversationId":resumed.map(|s| s.id),
            "preferredModeId":choice.mode,
            "preferredConfigValues":values,
        }))
    }
}

impl Preparation {
    pub(crate) fn ready_task(self) -> Option<Task<Option<Lease>>> {
        self.ready.load(Ordering::Acquire).then_some(self.task)
    }

    fn start(request: Value, api: Service, cx: &mut Context<Workspace>) -> Self {
        let executor = cx.background_executor().clone();
        let ready = Arc::new(AtomicBool::new(false));
        let signal = ready.clone();
        let payload = request.clone();
        let task = cx.spawn(async move |_, cx| {
            cx.background_executor().timer(START_DELAY).await;
            cx.background_executor()
                .spawn(async move {
                    let handle = api
                        .call::<Option<Handle>>("acp_prepare_session", json!({"request":payload}))
                        .ok()
                        .flatten()?;
                    signal.store(true, Ordering::Release);
                    Some(Lease {
                        handle,
                        api,
                        executor,
                    })
                })
                .await
        });
        Self {
            request,
            created: Instant::now(),
            ready,
            task,
        }
    }
}
