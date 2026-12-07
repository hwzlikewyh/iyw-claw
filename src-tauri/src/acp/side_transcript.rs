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

pub(super) async fn save(
    db: &DatabaseConnection,
    identity: (&str, &str),
    contents: (&SideNote, &str),
) -> Result<Value, DbError> {
    let (prefix, id) = identity;
    let (note, answer) = contents;
    let entry = json!({"id":id, "thread":note.thread, "purpose":note.purpose, "question":note.question, "answer":answer, "status":"completed"});
    app_metadata_service::upsert_value(db, &format!("{prefix}{id}"), &entry.to_string()).await?;
    Ok(entry)
}
