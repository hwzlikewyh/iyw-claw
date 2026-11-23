use crate::service::{Conversation, Service};
use serde::Deserialize;
use serde_json::{json, Value};

pub const PAGE_SIZE: usize = 100;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    pub id: i64,
    pub conversation_id: i32,
    pub display_name: String,
    pub path: String,
    pub kind: String,
    pub status: String,
    pub conversation_title: Option<String>,
}
#[derive(Clone)]
pub enum Hit {
    Chat(Conversation),
    Artifact(Artifact),
}
impl Hit {
    pub fn label(&self) -> &str {
        match self {
            Self::Chat(c) => c
                .title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("未命名会话"),
            Self::Artifact(a) => &a.display_name,
        }
    }
}
#[derive(Default)]
pub struct Results {
    pub rows: Vec<Hit>,
    pub next: Option<Value>,
    pub total_pages: usize,
    pub incomplete: bool,
}
pub struct Request {
    pub folder: Option<i32>,
    pub agent: Option<String>,
    pub query: String,
    pub cursor: Option<Value>,
    pub page: usize,
}
impl Request {
    pub fn conversations(&self, api: &Service) -> Result<Results, String> {
        #[derive(Deserialize)]
        struct Page {
            items: Vec<Conversation>,
            next_cursor: Option<Value>,
            #[serde(default)]
            incomplete: bool,
        }
        let data:Page=api.call("list_conversations_page",json!({"params":{"folderIds":self.folder.map(|id|vec![id]),
          "agentType":self.agent,"search":(!self.query.is_empty()).then_some(&self.query),"cursor":self.cursor,"pageSize":PAGE_SIZE}}))?;
        Ok(Results {
            rows: data.items.into_iter().map(Hit::Chat).collect(),
            next: data.next_cursor,
            incomplete: data.incomplete,
            ..Default::default()
        })
    }
    pub fn artifacts(&self, api: &Service) -> Result<Results, String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Page {
            items: Vec<Artifact>,
            page_size: usize,
            total: usize,
        }
        let data:Page=api.call("list_task_artifacts",json!({"folderId":self.folder,"search":self.query,"page":self.page,"pageSize":PAGE_SIZE}))?;
        Ok(Results {
            rows: data.items.into_iter().map(Hit::Artifact).collect(),
            total_pages: data.total.div_ceil(data.page_size.max(1)),
            ..Default::default()
        })
    }
}
