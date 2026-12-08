use super::side_question::SideNote;
use crate::db::{entities::app_metadata, error::DbError, service::app_metadata_service};
use crate::models::AgentType;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, QuerySelect};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const HISTORY_LIMIT: u64 = 20;

pub(super) fn prefix(agent: AgentType, session: &str) -> String {
    format!(
        "side.discussion.v1:{agent}:{:x}:",
        Sha256::digest(session.as_bytes())
    )
}

pub(super) async fn recent(db: &DatabaseConnection, prefix: &str) -> Result<Vec<Value>, DbError> {
    let rows = app_metadata::Entity::find()
        .select_only()
        .column(app_metadata::Column::Value)
        .filter(app_metadata::Column::Key.starts_with(prefix))
        .filter(app_metadata::Column::DeletedAt.is_null())
        .order_by_desc(app_metadata::Column::Id)
        .limit(HISTORY_LIMIT)
        .into_tuple::<String>()
        .all(db)
        .await?;
    rows.into_iter()
        .rev()
        .map(|row| serde_json::from_str(&row).map_err(|e| DbError::Validation(e.to_string())))
        .collect()
}

pub(crate) async fn verifications(
    db: &DatabaseConnection,
    conversation_id: i32,
) -> Result<Vec<Value>, DbError> {
    use crate::db::service::{conversation_service, conversation_session_segment_service};
    let summary = conversation_service::get_by_id(db, conversation_id).await?;
    let Some(active) = summary.external_id.as_deref() else {
        return Ok(Vec::new());
    };
    let mut ids: std::collections::HashSet<_> =
        conversation_session_segment_service::visible_history(db, &summary)
            .await?
            .into_iter()
            .filter_map(|s| s.external_id)
            .collect();
    ids.insert(active.to_owned());
    let keys = ids.into_iter().fold(sea_orm::Condition::any(), |keys, id| {
        keys.add(
            app_metadata::Column::Key
                .starts_with(format!("{}check:", prefix(summary.agent_type, &id))),
        )
    });
    let rows = app_metadata::Entity::find()
        .select_only()
        .column(app_metadata::Column::Value)
        .filter(keys)
        .filter(app_metadata::Column::DeletedAt.is_null())
        .order_by_asc(app_metadata::Column::Id)
        .into_tuple::<String>()
        .all(db)
        .await?;
    rows.into_iter()
        .map(|row| serde_json::from_str(&row).map_err(|e| DbError::Validation(e.to_string())))
        .collect()
}

pub(super) async fn save(
    db: &DatabaseConnection,
    identity: (&str, &str),
    contents: (&SideNote, &str),
) -> Result<Value, DbError> {
    let (prefix, id) = identity;
    let (note, answer) = contents;
    let mut entry = json!({"id":id, "thread":note.thread, "purpose":note.purpose, "question":note.question, "answer":answer, "status":"completed"});
    if let Some(source) = &note.source {
        entry["source"] = json!(source);
    }
    let kind = if note.source.is_some() { "check:" } else { "" };
    app_metadata_service::upsert_value(db, &format!("{prefix}{kind}{id}"), &entry.to_string())
        .await?;
    Ok(entry)
}
