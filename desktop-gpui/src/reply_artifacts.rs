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
#[path = "artifact_operations.rs"]
mod operations;
#[path = "reply_artifact_registration.rs"]
mod registration;
#[path = "generated_artwork.rs"]
mod generated;
pub(crate) use generated::{Batch, ResultView};
#[path = "artwork_results.rs"]
mod results;
pub(crate) use results::DesignPanel;
#[cfg(windows)]
pub(crate) use results::layers::psd::load as load_psd;
#[path = "reply_artifact_view.rs"]
mod view;
pub(crate) use operations::ArtifactOperations;
pub(crate) use registration::{evidence, Evidence, Registration};
#[path = "reply_artifact_collection.rs"]
mod collection;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Artifact {
    id: i64,
    conversation_id: i32,
    message_id: Option<String>,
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
    loading: bool,
    reload_pending: bool,
    error: Option<String>,
    watch: Option<Task<()>>,
}
impl Workspace {
    pub(crate) fn refresh_reply_artifacts(&mut self, cx: &mut Context<Self>) {
        self.watch_reply_artifact_changes(cx);
        if self.reply_artifacts.loading {
            self.reply_artifacts.reload_pending = true;
            return;
        }
        let Some(id) = self.selected.as_ref().map(|c| c.id) else {
            return;
        };
        self.reply_artifacts.loading = true;
        let epoch = self.epoch;
        self.run(
            cx,
            move |api| load(&api, id),
            move |s, result, cx| {
                if s.epoch != epoch || !s.active(id) {
                    return;
                }
                s.reply_artifacts.loading = false;
                match result {
                    Ok(items) => {
                        s.reply_artifacts.items = items;
                        s.reply_artifacts.error = None;
                    }
                    Err(error) => {
                        eprintln!("读取会话 {id} 成果失败：{error}");
                        s.reply_artifacts.error = Some(error);
                    }
                }
                s.history.layout.remeasure_items(1..s.history.len() + 1);
                if std::mem::take(&mut s.reply_artifacts.reload_pending) {
                    s.refresh_reply_artifacts(cx);
                }
                cx.notify();
            },
        );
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
            loop {
                let service = api.clone();
                let (next, changed) = cx
                    .background_executor()
                    .spawn(async move { artifact_change(service, socket, conversation) })
                    .await;
                socket = next;
                let Ok(()) = owner.update(cx, |workspace, cx| {
                    if workspace.epoch == epoch && workspace.active(conversation) && changed {
                        workspace.refresh_reply_artifacts(cx);
                    }
                }) else {
                    break;
                };
                if socket.is_none() {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(2))
                        .await;
                }
            }
        }));
    }

    pub(super) fn open_reply_artifact_collection(
        &mut self,
        items: Vec<Artifact>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        collection::open(self, items, w, cx);
    }
}

fn artifact_change(
    api: crate::service::Service,
    socket: Option<tungstenite::WebSocket<std::net::TcpStream>>,
    conversation: i32,
) -> (Option<tungstenite::WebSocket<std::net::TcpStream>>, bool) {
    use tungstenite::{Error, Message};
    let mut socket = match socket {
        Some(socket) => socket,
        None => match api.notification_socket() {
            Ok(socket) => {
                let _ = socket
                    .get_ref()
                    .set_read_timeout(Some(std::time::Duration::from_secs(1)));
                socket
            }
            Err(_) => return (None, false),
        },
    };
    match socket.read() {
        Ok(Message::Text(text)) => {
            let changed = serde_json::from_str::<Value>(&text).is_ok_and(|event| {
                event["channel"] == "task-artifact://changed"
                    && event["payload"]["conversationId"].as_i64() == Some(i64::from(conversation))
            });
            (Some(socket), changed)
        }
        Ok(Message::Close(_)) => (None, false),
        Ok(_) => (Some(socket), false),
        Err(Error::Io(error))
            if matches!(
                error.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) =>
        {
            (Some(socket), false)
        }
        Err(_) => (None, false),
    }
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
