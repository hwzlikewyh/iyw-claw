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
#[path = "reply_artifact_registration.rs"]
mod registration;
#[path = "reply_artifact_view.rs"]
mod view;
#[path = "artifact_operations.rs"]
mod operations;
pub(crate) use operations::ArtifactOperations;
pub(crate) use registration::registered_ids;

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
        Self { id: item.id, conversation_id: item.conversation_id, message_id: None,
            path: item.path, display_name: item.display_name, kind: item.kind, status: item.status }
    }
}
#[derive(Default)]
pub(crate) struct Artifacts {
    items: Vec<Artifact>,
    loading: bool,
    error: Option<String>,
}
impl Workspace {
    pub(crate) fn refresh_reply_artifacts(&mut self, cx: &mut Context<Self>) {
        if self.reply_artifacts.loading {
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
                cx.notify();
            },
        );
    }
}
fn load(api: &crate::service::Service, conversation: i32) -> Result<Vec<Artifact>, String> {
    #[derive(Deserialize)]
    struct Page {
        items: Vec<Artifact>,
        total: usize,
    }
    const PAGE_SIZE: usize = 100;
    let mut items = Vec::new();
    let mut page = 1;
    loop {
        let result:Page=api.call("list_task_artifacts",json!({"conversationId":conversation,"page":page,"pageSize":PAGE_SIZE,"latestTurnOnly":false}))?;
        let empty = result.items.is_empty();
        items.extend(result.items);
        if items.len() >= result.total || empty {
            break;
        }
        page += 1;
    }
    Ok(items)
}
