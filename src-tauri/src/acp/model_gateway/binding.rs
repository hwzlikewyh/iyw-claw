//! 会话地址只在本机生效。转发前剥离连接标识，继续使用原有端点白名单和账号鉴权。
use axum::http::HeaderMap;

use super::error::GatewayError;
use crate::acp::{manager::ConnectionManager, SessionState};
use crate::models::AgentType;

const SESSION_PREFIX: &str = "/session/";

pub(crate) fn session_url(session: &SessionState) -> Option<String> {
    if session.agent_type != AgentType::ClaudeCode || session.gateway_models.native().is_none() {
        return None;
    }
    let id = uuid::Uuid::parse_str(&session.connection_id).ok()?;
    let base = super::base_url(true)?;
    let root = base.strip_suffix("/anthropic")?;
    Some(format!("{root}{SESSION_PREFIX}{id}/anthropic"))
}

pub(super) struct SessionKey {
    pub agent: AgentType,
    pub connection: Option<String>,
    pub external: Option<String>,
}

impl SessionKey {
    pub async fn connection_id(&self, manager: &ConnectionManager) -> Option<String> {
        if let Some(id) = &self.connection {
            return Some(id.clone());
        }
        manager
            .find_connection_by_external_id(self.external.as_deref()?, self.agent)
            .await
    }

    // 长连接只绑定宿主连接，模型在每次发送数据帧时按回合读取。
    pub async fn pin(&mut self, manager: &ConnectionManager) {
        self.connection = self.connection_id(manager).await;
    }

    fn from_headers(headers: &HeaderMap) -> Option<Self> {
        let (agent, id) = if let Some(id) = headers.get("x-claude-code-session-id") {
            (AgentType::ClaudeCode, id)
        } else {
            let id = headers
                .get("thread-id")
                .or_else(|| headers.get("session-id"))
                .or_else(|| headers.get("session_id"))?;
            (AgentType::Codex, id)
        };
        let id = id.to_str().ok()?.trim();
        (!id.is_empty()).then(|| Self {
            agent,
            connection: None,
            external: Some(id.to_owned()),
        })
    }
}

pub(super) fn resolve(
    path: &str,
    headers: &HeaderMap,
) -> Result<(String, Option<SessionKey>), GatewayError> {
    let Some(bound) = path.strip_prefix(SESSION_PREFIX) else {
        return Ok((path.to_owned(), SessionKey::from_headers(headers)));
    };
    let (id, endpoint) = bound
        .split_once("/anthropic/v1/")
        .ok_or_else(|| GatewayError::input("Invalid local session endpoint"))?;
    let id = uuid::Uuid::parse_str(id)
        .map_err(|_| GatewayError::input("Invalid local session identifier"))?;
    let session = SessionKey {
        agent: AgentType::ClaudeCode,
        connection: Some(id.to_string()),
        external: headers
            .get("x-claude-code-session-id")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned),
    };
    Ok((format!("/anthropic/v1/{endpoint}"), Some(session)))
}
