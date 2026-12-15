use super::super::{helpers::contains_potential_secret, UserMemoryDocumentId};
use crate::app_error::AppCommandError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const MAX_CHARS: usize = 65_536;
pub(super) const MAX_ITEMS: usize = 2048;
const MAX_REMOVED: usize = 8192;
const MAX_BODY: usize = 2 * 1024 * 1024;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Item {
    pub key: String,
    pub kind: String,
    pub content: String,
    pub provisional: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub updated_at: String,
}

pub(super) fn key(kind: &str, content: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(format!("{kind}\0{}", content.trim()).as_bytes())
    )
}

pub(super) fn allowed(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    static SENSITIVE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let pattern = SENSITIVE.get_or_init(|| regex::Regex::new(
        r"(?i)(?:(?:bearer|api[_ -]?key|access[_ -]?token|refresh[_ -]?token|secret|token)\s*[:= ]|[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}|(?:^|[^0-9])1[3-9][0-9]{9}(?:[^0-9]|$))",
    ).expect("valid privacy pattern"));
    !pattern.is_match(text)
        && !text.trim().is_empty()
        && text.chars().count() <= MAX_CHARS
        && !contains_potential_secret(text)
        && ![
            "<!--",
            "<quoted_room_history>",
            ";base64,",
            "api-key",
            "secret=",
            "secret:",
            "token=",
            "私钥",
            "\0",
        ]
        .iter()
        .any(|m| lower.contains(m))
}

impl Item {
    pub fn new(kind: &str, text: &str, provisional: bool) -> Self {
        Self {
            key: key(kind, text),
            kind: kind.into(),
            content: text.trim().to_string(),
            provisional,
            updated_at: String::new(),
        }
    }
    pub fn document(&self) -> UserMemoryDocumentId {
        match self.kind.as_str() {
            "profile" => UserMemoryDocumentId::Profile,
            "soul" => UserMemoryDocumentId::Soul,
            _ => UserMemoryDocumentId::Memory,
        }
    }
    pub fn valid(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "memory" | "profile" | "soul" | "preference"
        ) && (self.kind != "preference" || self.provisional)
            && self.key == key(&self.kind, &self.content)
            && allowed(&self.content)
    }
}

#[derive(Clone, Deserialize, PartialEq, Eq)]
pub(super) struct VectorSpace {
    pub model: String,
    pub dimensions: usize,
    pub metric: String,
}

#[derive(Default, Clone, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Snapshot {
    pub vector_spaces: Vec<VectorSpace>,
    pub scope: String,
    pub version: String,
    pub items: Vec<Item>,
    pub removed: BTreeSet<String>,
    pub unchanged: bool,
}

impl Snapshot {
    pub fn validate(&self, expected: &str) -> Result<(), AppCommandError> {
        let valid = |v: &str| super::super::is_lower_hex_string(v, 64);
        if !valid(&self.scope)
            || (!expected.is_empty() && self.scope != expected)
            || self.version.parse::<u64>().is_err()
            || self.items.len() > MAX_ITEMS
            || self.removed.len() > MAX_REMOVED
            || self
                .items
                .iter()
                .map(|item| &item.key)
                .collect::<BTreeSet<_>>()
                .len()
                != self.items.len()
            || self.unchanged && (!self.items.is_empty() || !self.removed.is_empty())
            || self.removed.iter().any(|k| !valid(k))
            || self
                .items
                .iter()
                .any(|i| !i.valid() || self.removed.contains(&i.key))
        {
            return Err(AppCommandError::configuration_invalid("云端记忆内容无效"));
        }
        Ok(())
    }
}

// 仅持久化归属和内容摘要，远端正文只在登录会话的内存中存在。
#[derive(Default, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub(in crate::user_memory) struct Ledger {
    pub scope: String,
    pub uploaded: BTreeMap<String, String>,
    pub suppressed: BTreeSet<String>,
    pub pending: BTreeSet<String>,
    pub restored: BTreeSet<String>,
    pub generation: String,
}

#[derive(Serialize, Default)]
pub(super) struct Change<'a> {
    pub scope: &'a str,
    pub version: &'a str,
    pub upserts: Vec<&'a Item>,
    pub remove: Vec<&'a String>,
    pub restore: Vec<&'a String>,
}

#[derive(Deserialize)]
struct Envelope {
    code: i32,
    data: serde_json::Value,
}

pub(super) struct Access {
    pub token: crate::acp::account_credentials::AccountAccessToken,
    pub fingerprint: [u8; 32],
    pub cancel: tokio_util::sync::CancellationToken,
}

pub(super) fn access() -> Option<Access> {
    let (token, fingerprint, cancel) =
        crate::commands::iyw_account::iyw_account_mcp_credentials_core().ok()?;
    Some(Access {
        token: token?,
        fingerprint,
        cancel,
    })
}

impl Access {
    pub fn current(&self) -> bool {
        !self.cancel.is_cancelled() && access().is_some_and(|a| a.fingerprint == self.fingerprint)
    }
    pub async fn request(
        &self,
        op: &str,
        input: &impl Serialize,
        scope: &str,
    ) -> Result<Snapshot, AppCommandError> {
        if !self.current() {
            return Err(expired());
        }
        let body = serde_json::to_vec(input)
            .map_err(|_| AppCommandError::invalid_input("记忆同步请求无效"))?;
        if body.len() > MAX_BODY {
            return Err(AppCommandError::invalid_input("记忆同步容量超限"));
        }
        let base = crate::commands::iyw_account::FUSION_API_BASE_URL;
        #[cfg(test)]
        let base = TEST_ENDPOINT.get().map(String::as_str).unwrap_or(base);
        let req = super::super::cloud_retrieval::client()?
            .post(format!("{base}/v1/memory/{op}"))
            .header("token", self.token.expose())
            .header("Content-Type", "application/json")
            .body(body);
        let response = tokio::select! {
            _=self.cancel.cancelled()=>return Err(expired()),
            result=req.send()=>result.map_err(|_|AppCommandError::network("无法连接账号记忆服务"))?
        };
        if matches!(
            response.status(),
            reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN
        ) {
            return Err(expired());
        }
        let answer: Envelope = tokio::select! {
            _=self.cancel.cancelled()=>return Err(expired()),
            answer=super::super::cloud_retrieval::decode_response(response)=>answer?
        };
        if !self.current() {
            return Err(expired());
        }
        if answer.code != 1 {
            return Err(remote_error(
                answer.data["errorCode"].as_str().unwrap_or_default(),
            ));
        }
        let data: Snapshot = serde_json::from_value(answer.data)
            .map_err(|_| AppCommandError::network("账号记忆响应无效"))?;
        data.validate(scope)?;
        Ok(data)
    }
}
pub(super) fn expired() -> AppCommandError {
    AppCommandError::authentication_failed("登录状态已变化，请重新同步记忆")
}
fn remote_error(code: &str) -> AppCommandError {
    match code {
        "memory_scope" | "authentication_failed" | "token_required" => expired(),
        "memory_conflict" => super::super::helpers::conflict("其他设备已更新，请重新同步"),
        "memory_invalid" => AppCommandError::invalid_input("已拦截敏感或无效的记忆"),
        "memory_limit" => AppCommandError::invalid_input("账号记忆容量已满"),
        _ => AppCommandError::network("账号记忆服务暂不可用"),
    }
}

#[cfg(test)]
pub(super) static TEST_ENDPOINT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
