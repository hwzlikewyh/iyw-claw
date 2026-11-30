use crate::service::Service;
use gpui_kit::component::input::{InlineToken, InputContent};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const LIMIT: usize = 32;
pub const TOKEN_PREFIX: &str = "knowledge-selection:";

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub category: u8,
    pub kind: String,
    pub id: String,
    pub name: String,
    pub folder_id: String,
}
impl Choice {
    pub fn key(&self) -> String {
        format!("{}:{}:{}", self.category, self.kind, self.id)
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Selection {
    pub scope: String,
    pub revision: u64,
    pub selected: Vec<Choice>,
}
impl Selection {
    pub fn read(token: &InlineToken) -> Option<Self> {
        serde_json::from_str(token.id().strip_prefix(TOKEN_PREFIX)?).ok()
    }
    pub fn from_content(content: &InputContent) -> Option<Self> {
        content
            .tokens()
            .iter()
            .find_map(|span| Self::read(span.token()))
    }
    pub fn label(&self) -> String {
        if self.selected.len() == 1 {
            self.selected[0].name.clone()
        } else {
            format!("知识库引用（{} 项）", self.selected.len())
        }
    }
    pub fn token(&self) -> Result<InlineToken, String> {
        self.validate()?;
        let data = serde_json::to_string(self).map_err(|e| e.to_string())?;
        Ok(InlineToken::new(format!("{TOKEN_PREFIX}{data}"), "\u{fffc}").with_label(self.label()))
    }
    pub fn blocks(&self) -> Result<Vec<Value>, String> {
        self.validate()?;
        Ok(self.selected.iter().map(|choice| json!({
            "type":"resource_link",
            "uri":format!("iyw-knowledge://source/{}/{}/{}/{}/{}", self.scope, choice.category, choice.kind, choice.id, choice.folder_id),
            "name":choice.name,
            "mime_type":"application/vnd.iyw.knowledge-source"
        })).collect())
    }
    fn validate(&self) -> Result<(), String> {
        let scope_valid =
            self.scope.len() == 64 && self.scope.bytes().all(|c| c.is_ascii_hexdigit());
        let mut seen = std::collections::HashSet::new();
        let valid_id =
            |id: &str| !id.is_empty() && id.len() <= 128 && id.bytes().all(|c| c.is_ascii_digit());
        let valid = self.selected.iter().all(|s| {
            s.category <= 1
                && matches!(s.kind.as_str(), "file" | "folder")
                && valid_id(&s.id)
                && valid_id(&s.folder_id)
                && (s.kind != "folder" || s.id == s.folder_id)
                && !s.name.trim().is_empty()
                && s.name.chars().count() <= 512
                && seen.insert(s.key())
        });
        if !scope_valid || self.selected.len() > LIMIT || !valid {
            return Err("知识库引用无效，请重新选择".into());
        }
        Ok(())
    }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub folder_id: String,
    pub folder_name: String,
    pub file_count: usize,
    #[serde(default)]
    pub children: Vec<Folder>,
}
impl Folder {
    pub fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self.folder_name.to_lowercase().contains(query)
            || self.children.iter().any(|child| child.matches(query))
    }
    pub fn contains(&self, id: &str) -> bool {
        self.folder_id == id || self.children.iter().any(|child| child.contains(id))
    }
    pub fn choice(&self, category: u8) -> Choice {
        Choice {
            category,
            kind: "folder".into(),
            id: self.folder_id.clone(),
            name: self.folder_name.clone(),
            folder_id: self.folder_id.clone(),
        }
    }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct File {
    pub file_id: String,
    pub file_name: String,
    pub folder_id: String,
    pub doc_id: Option<String>,
}
impl File {
    pub fn choice(&self, category: u8) -> Choice {
        Choice {
            category,
            kind: "file".into(),
            id: self.file_id.clone(),
            name: self.file_name.clone(),
            folder_id: self.folder_id.clone(),
        }
    }
}

#[derive(Deserialize)]
pub struct FilePage {
    pub list: Vec<File>,
    pub total: usize,
}

pub fn current(api: &Service) -> Result<Selection, String> {
    api.call("knowledge_selection_get", json!({"conversationId":null}))
}

pub fn scoped<T>(
    api: &Service,
    scope: &str,
    read: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    if current(api)?.scope != scope {
        return Err("账号或空间已变更，请重新打开知识库".into());
    }
    let result = read()?;
    if current(api)?.scope != scope {
        return Err("账号或空间已变更，请重新打开知识库".into());
    }
    Ok(result)
}
