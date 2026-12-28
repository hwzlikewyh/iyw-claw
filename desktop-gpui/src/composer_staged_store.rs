use super::PromptDraft;
use crate::{account_data::Profile, service::Conversation};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, io::Write, path::PathBuf};

pub(super) const PREFIX: &str = "agent-input-setup-";
pub(super) const STORAGE_ERROR: &str = "无法读写本机待发消息，请保留原文并检查存储空间。";
pub(super) const CONFIRM: &str = "消息已暂存到本机。确认当前模型后，点击「重试」继续发送。";
pub(super) const STALLED: &str = "消息仍在队列中，请查看当前会话的连接状态和所选模型。";

#[derive(Clone, Default, PartialEq)]
pub(super) enum Phase {
    #[default]
    Blocked,
    Ready,
    Preparing(uuid::Uuid),
    Waiting,
    Sending,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Entry {
    pub id: String,
    pub display: String,
    pub blocks: Vec<Value>,
    pub mode: Option<String>,
    pub(super) queued_at: u64,
    #[serde(skip)]
    pub phase: Phase,
    #[serde(skip)]
    pub retry: bool,
    #[serde(skip)]
    skill: Option<crate::scenario_content::Skill>,
    #[serde(skip)]
    plugins: Vec<crate::composer_plugin::Plugin>,
}

impl Entry {
    pub fn new(draft: PromptDraft, mode: Option<String>) -> Self {
        let elapsed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        Self {
            id: format!("{PREFIX}{}", uuid::Uuid::new_v4()),
            display: draft.display,
            blocks: draft.blocks,
            mode,
            queued_at: elapsed.as_millis() as u64,
            skill: draft.skill,
            plugins: draft.plugins,
            phase: Phase::Ready,
            retry: false,
        }
    }

    pub fn persistent(&self) -> bool {
        self.skill.is_none() && self.plugins.is_empty()
    }

    pub fn editable(&self) -> bool {
        self.persistent() && self.blocks.len() == 1 && self.blocks[0]["type"] == "text"
            && self.blocks[0]["text"] == self.display
    }

    pub fn draft(&self) -> PromptDraft {
        PromptDraft {
            content: self.display.clone().into(),
            display: self.display.clone(),
            blocks: self.blocks.clone(),
            skill: self.skill.clone(),
            plugins: self.plugins.clone(),
        }
    }

    fn valid(&self) -> bool {
        self.id.strip_prefix(PREFIX).is_some_and(|s| uuid::Uuid::parse_str(s).is_ok())
            && !self.blocks.is_empty() && self.blocks.iter().all(valid_block)
    }
}

fn valid_block(block: &Value) -> bool {
    match block["type"].as_str() {
        Some("text") => block["text"].is_string(),
        Some("resource") => block["uri"].is_string(),
        Some("resource_link") => block["uri"].is_string() && block["name"].is_string(),
        Some("image") => block["mime_type"].is_string() && (block["local_path"].is_string()
            || block["uri"].is_string() || block["data"].is_string()),
        _ => false,
    }
}

// 本机服务端口每次启动都可能变化，使用实际数据目录区分工作台。
pub(super) fn path(profile: &Profile, chat: &Conversation) -> Option<PathBuf> {
    if !profile.logged_in || profile.workspace_pending || chat.id <= 0 { return None; }
    let user = profile.user_id.as_deref().filter(|id| !id.trim().is_empty())?;
    let session = chat.external_id.as_deref().filter(|id| !id.trim().is_empty())?;
    let data = std::env::var_os("IYW_CLAW_DATA_DIR").unwrap_or_default();
    let scope = (data.to_string_lossy(), user, &profile.org_code, chat.id, session, &chat.agent_type);
    let hash = Sha256::digest(serde_json::to_vec(&scope).ok()?);
    Some(crate::preferences_root()?.join("queued-inputs").join(format!("{hash:x}.json")))
}

pub(super) struct Batch {
    pub items: Vec<Entry>,
    pub error: Option<String>,
    pub path: PathBuf,
    pub timer: Option<(String, gpui_kit::Task<()>)>,
    digest: Option<[u8; 32]>,
}

fn read(path: &PathBuf) -> Result<Option<Vec<u8>>, &'static str> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(STORAGE_ERROR),
    }
}

impl Batch {
    pub fn open(path: PathBuf) -> Result<Self, &'static str> {
        let bytes = read(&path)?;
        let mut items: Vec<Entry> = serde_json::from_slice(bytes.as_deref().unwrap_or(b"[]"))
            .map_err(|_| STORAGE_ERROR)?;
        let mut seen = HashSet::new();
        if items.iter().any(|item| !item.valid() || !seen.insert(item.id.as_str())) {
            return Err(STORAGE_ERROR);
        }
        for item in &mut items { item.retry = true; }
        let digest = bytes.map(|bytes| Sha256::digest(bytes).into());
        let error = (!items.is_empty()).then(|| CONFIRM.to_owned());
        Ok(Self { items, error, path, timer: None, digest })
    }

    // 文件只含待发块和附件引用。先替换成功再清空输入框，编辑和重排也沿用这条路径。
    pub fn commit(&mut self, items: Vec<Entry>) -> Result<(), &'static str> {
        let durable: Vec<_> = items.iter().filter(|entry| entry.persistent()).collect();
        let bytes = (!durable.is_empty()).then(|| serde_json::to_vec(&durable))
            .transpose().map_err(|_| STORAGE_ERROR)?;
        let next = bytes.as_ref().map(|b| Sha256::digest(b).into());
        if next != self.digest {
            let existing = read(&self.path)?.map(|b| <[u8; 32]>::from(Sha256::digest(b)));
            if existing != self.digest {
                return Err("待发消息已在其他窗口更新，请重新打开会话后确认。");
            }
            self.write(bytes.as_deref()).map_err(|_| STORAGE_ERROR)?;
            self.digest = next;
        }
        self.items = items;
        Ok(())
    }

    fn write(&self, bytes: Option<&[u8]>) -> std::io::Result<()> {
        let Some(bytes) = bytes else { return fs::remove_file(&self.path) };
        let parent = self.path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        let mut staged = tempfile::NamedTempFile::new_in(parent)?;
        staged.write_all(bytes)?;
        staged.persist(&self.path)?;
        Ok(())
    }
}
