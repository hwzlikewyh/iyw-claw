use crate::{appearance::Colors, dialog_controls::text, workspace::Workspace};
use gpui_kit::{
    component::{h_flex, v_flex, Icon},
    prelude::FluentBuilder,
    *,
};
use serde::Deserialize;
use serde_json::{json, Value};
#[path = "reply_artifact_actions.rs"]
mod actions;
#[path = "reply_artifact_carousel.rs"]
mod carousel;
#[path = "generated_artwork.rs"]
mod generated;
#[path = "artifact_operations.rs"]
mod operations;
#[path = "reply_artifact_registration.rs"]
mod registration;
pub(crate) use generated::{Batch, ResultView};
#[path = "artwork_results.rs"]
mod results;
#[cfg(windows)]
pub(crate) use results::layers::psd::load as load_psd;
pub(crate) use results::DesignPanel;
#[path = "reply_artifact_view.rs"]
mod view;
pub(crate) use operations::ArtifactOperations;
pub(crate) use registration::{evidence, Evidence, Registration};

#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Artifact {
    id: i64,
    conversation_id: i32,
    message_id: Option<String>,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    last_checked_at: String,
    path: String,
    display_name: String,
    kind: String,
    status: String,
}
impl From<crate::search::Artifact> for Artifact {
    fn from(item: crate::search::Artifact) -> Self {
        Self {
            id: item.id,
            conversation_id: item.conversation_id,
            message_id: None,
            created_at: String::new(),
            last_checked_at: String::new(),
            path: item.path,
            display_name: item.display_name,
            kind: item.kind,
            status: item.status,
        }
    }
}
#[derive(Default)]
pub(crate) struct Artifacts {
    items: Vec<Artifact>,
    operations: Option<Entity<ArtifactOperations>>,
    loading: Option<Task<()>>,
    debounce: Option<Task<()>>,
    reload_pending: bool,
    error: Option<String>,
    watch: Option<Task<()>>,
}
const CHANGE_DELAY: std::time::Duration = std::time::Duration::from_millis(80);
const RECONNECT_DELAY: std::time::Duration = std::time::Duration::from_secs(2);

impl Workspace {
    pub(crate) fn refresh_reply_artifacts(&mut self, cx: &mut Context<Self>) {
        self.watch_reply_artifact_changes(cx);
        if self.reply_artifacts.loading.is_some() {
            self.reply_artifacts.reload_pending = true;
            return;
        }
        let Some(id) = self.selected.as_ref().map(|c| c.id) else {
            return;
        };
        let Some(api) = self.api.clone() else { return };
        let epoch = self.epoch;
        self.reply_artifacts.loading = Some(cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { load(&api, id) })
                .await;
            let _ = view.update(cx, |s, cx| {
                if s.epoch == epoch && s.active(id) {
                    s.apply_reply_artifacts(result, cx);
                }
            });
        }));
    }

    fn apply_reply_artifacts(
        &mut self,
        result: Result<Vec<Artifact>, String>,
        cx: &mut Context<Self>,
    ) {
        self.reply_artifacts.loading = None;
        if std::mem::take(&mut self.reply_artifacts.reload_pending) {
            self.refresh_reply_artifacts(cx);
        }
        match result {
            Ok(items) => {
                self.reply_artifacts.error = None;
                if self.reply_artifacts.items == items {
                    return;
                }
                self.reply_artifacts.items = items;
                self.history
                    .layout
                    .remeasure_items(1..self.history.len() + 1);
                cx.notify();
            }
            Err(error) => {
                let error = crate::request_error::sanitize(&error);
                if self.reply_artifacts.error.as_ref() != Some(&error) {
                    eprintln!("读取会话成果失败：{error}");
                }
                self.reply_artifacts.error = Some(error);
            }
        }
    }

    fn changed_artifacts(&mut self, changed: Option<i32>, cx: &mut Context<Self>) {
        // 侧栏只取根会话。已知为其他根会话的事件无需刷新，子会话沿用后端的继承范围。
        if changed
            .is_some_and(|id| !self.active(id) && self.sessions.iter().any(|row| row.id == id))
        {
            return;
        }
        self.reply_artifacts.debounce = Some(cx.spawn(async move |owner, cx| {
            cx.background_executor().timer(CHANGE_DELAY).await;
            let _ = owner.update(cx, |workspace, cx| {
                workspace.reply_artifacts.debounce = None;
                workspace.refresh_reply_artifacts(cx);
            });
        }));
    }

    fn watch_reply_artifact_changes(&mut self, cx: &mut Context<Self>) {
        if self.reply_artifacts.watch.is_some() {
            return;
        }
        let (Some(api), Some(conversation)) = (
            self.api.clone(),
            self.selected.as_ref().map(|selected| selected.id),
        ) else {
            return;
        };
        let epoch = self.epoch;
        self.reply_artifacts.watch = Some(cx.spawn(async move |owner, cx| {
            let mut socket = None;
            let mut reconnect = false;
            loop {
                let service = api.clone();
                let (next, changed) = cx
                    .background_executor()
                    .spawn(async move { artifact_change(service, socket, reconnect).await })
                    .await;
                socket = next;
                if socket.is_none() {
                    reconnect = true;
                    cx.background_executor().timer(RECONNECT_DELAY).await;
                    continue;
                }
                let Some(changed) = changed else { continue };
                if owner
                    .update(cx, |workspace, cx| {
                        if workspace.epoch == epoch && workspace.active(conversation) {
                            workspace.changed_artifacts(changed, cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
                reconnect = false;
            }
        }));
    }
}
impl Artifacts {
    fn contains(&self, item: &Artifact) -> bool {
        self.items
            .iter()
            .any(|row| row.id == item.id && row.conversation_id == item.conversation_id)
    }
}

async fn artifact_change(
    api: crate::service::Service,
    socket: Option<crate::service::Notifications>,
    reconnect: bool,
) -> (Option<crate::service::Notifications>, Option<Option<i32>>) {
    let Some(mut socket) = socket.or_else(|| api.notifications().ok()) else {
        return (None, None);
    };
    if reconnect {
        return (Some(socket), Some(None));
    }
    let Ok(event) = socket.read(&["task-artifact://changed"]).await else {
        return (None, None);
    };
    let changed = event.map(|event| {
        event.payload["conversationId"]
            .as_i64()
            .and_then(|id| i32::try_from(id).ok())
    });
    (Some(socket), changed)
}
fn load(api: &crate::service::Service, conversation: i32) -> Result<Vec<Artifact>, String> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Page {
        Paged { items: Vec<Artifact>, total: usize },
        Legacy(Vec<Artifact>),
    }
    const PAGE_SIZE: usize = 100;
    let mut items = Vec::new();
    let mut page = 1;
    loop {
        let result:Page=api.call("list_task_artifacts",json!({"conversationId":conversation,"page":page,"pageSize":PAGE_SIZE,"latestTurnOnly":false}))?;
        let (batch, total) = match result {
            Page::Paged { items, total } => (items, total),
            Page::Legacy(all) => return Ok(all),
        };
        let empty = batch.is_empty();
        items.extend(batch);
        if items.len() >= total || empty {
            break;
        }
        page += 1;
    }
    Ok(items)
}
