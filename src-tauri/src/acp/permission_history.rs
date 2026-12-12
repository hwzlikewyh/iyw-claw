use super::session_state::SessionState;
use crate::db::{error::DbError, service::app_metadata_service};
use chrono::{DateTime, Utc};
use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub struct Decision {
    pub request_id: String,
    pub tool: String,
    pub kind: String,
    pub option: String,
    pub answered_at: DateTime<Utc>,
}

fn prefix(agent: crate::models::AgentType, session: &str) -> String {
    use sha2::{Digest, Sha256};
    format!(
        "permission.history.v1:{agent}:{:x}:",
        Sha256::digest(session.as_bytes())
    )
}

pub(super) struct PendingWrite {
    db: DatabaseConnection,
    key: String,
    decision: Decision,
}

impl PendingWrite {
    pub fn capture(state: &SessionState, request: &str, option: &str) -> Option<Self> {
        let pending = state
            .pending_permission
            .as_ref()
            .filter(|p| p.request_id == request)?;
        let selected = pending.options.iter().find(|o| o.option_id == option)?;
        let prefix = prefix(state.agent_type, state.external_id.as_deref()?);
        Some(Self {
            db: state.permission_history_db.clone()?,
            key: format!("{prefix}{}:{request}", state.connection_id),
            decision: Decision {
                request_id: request.into(),
                tool: pending
                    .tool_call
                    .get("kind")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&pending.tool_call_id)
                    .chars()
                    .take(180)
                    .collect(),
                kind: selected.kind.clone(),
                option: selected.name.clone(),
                answered_at: Utc::now(),
            },
        })
    }

    pub async fn save(self) -> Result<(), DbError> {
        let value = serde_json::to_string(&self.decision)
            .map_err(|e| DbError::Validation(e.to_string()))?;
        app_metadata_service::upsert_value(&self.db, &self.key, &value).await
    }
}

pub async fn list(db: &DatabaseConnection, conversation_id: i32) -> Result<Vec<Decision>, DbError> {
    let conversation =
        crate::db::service::conversation_service::get_by_id(db, conversation_id).await?;
    let Some(session) = conversation.external_id else {
        return Ok(Vec::new());
    };
    let values = app_metadata_service::list_values_by_key_prefix(
        db,
        &prefix(conversation.agent_type, &session),
    )
    .await?;
    let mut decisions: Vec<Decision> = values
        .into_iter()
        .map(|value| serde_json::from_str(&value))
        .collect::<Result<_, _>>()
        .map_err(|e| DbError::Validation(e.to_string()))?;
    decisions.sort_by_key(|decision| std::cmp::Reverse(decision.answered_at));
    Ok(decisions)
}
