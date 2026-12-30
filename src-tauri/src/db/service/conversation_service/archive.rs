use crate::db::entities::{
    conversation::{self, ConversationStatus},
    opened_tab,
};
use crate::db::error::DbError;
use crate::db::service::app_metadata_service as metadata;
use crate::web::event_bridge::{emit_event, EventEmitter};
use chrono::{DateTime, Duration, Utc};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, QueryFilter, QuerySelect,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

use super::{listing, ConversationPageRequest};

const KEY: &str = "conversation.archive.v1";
const DEFAULT_DAYS: u16 = 30;
const NEVER: u16 = 0;
const EVENT: &str = "conversation://archive-changed";

#[derive(Serialize, Deserialize)]
pub struct ArchiveState {
    days: u16,
    archived: BTreeMap<i32, DateTime<Utc>>,
    #[serde(default)]
    restored: BTreeMap<i32, DateTime<Utc>>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ArchiveRequest {
    Read,
    Sweep,
    SetDays { days: u16 },
    Archive { ids: Vec<i32> },
    Restore { ids: Vec<i32> },
}

fn invalid(reason: &str) -> DbError {
    DbError::Validation(reason.to_owned())
}

async fn load(conn: &impl ConnectionTrait) -> Result<ArchiveState, DbError> {
    let Some(value) = metadata::get_value_conn(conn, KEY).await? else {
        return Ok(ArchiveState {
            days: DEFAULT_DAYS,
            archived: BTreeMap::new(),
            restored: BTreeMap::new(),
        });
    };
    let state: ArchiveState = serde_json::from_str(&value)
        .map_err(|_| invalid("Invalid conversation archive metadata"))?;
    if !matches!(state.days, NEVER | DEFAULT_DAYS | 60 | 180) {
        return Err(invalid("Unsupported archive period"));
    }
    Ok(state)
}

pub(crate) async fn archived_ids(conn: &DatabaseConnection) -> Result<HashSet<i32>, DbError> {
    Ok(load(conn).await?.archived.into_keys().collect())
}

fn eligible() -> sea_orm::Select<conversation::Entity> {
    listing::query(&ConversationPageRequest::default())
        .filter(conversation::Column::Status.ne(ConversationStatus::InProgress))
}

async fn sweep(conn: &impl ConnectionTrait, state: &mut ArchiveState) -> Result<bool, DbError> {
    if state.days == NEVER {
        return Ok(false);
    }
    let now = Utc::now();
    let cutoff = now - Duration::days(i64::from(state.days));
    let open = opened_tab::Entity::find()
        .select_only()
        .column(opened_tab::Column::ConversationId)
        .filter(opened_tab::Column::ConversationId.is_not_null())
        .into_tuple::<i32>()
        .all(conn)
        .await?;
    let protected: HashSet<_> = open.into_iter().collect();
    let rows = eligible()
        .select_only()
        .column(conversation::Column::Id)
        .column(conversation::Column::UpdatedAt)
        .filter(conversation::Column::PinnedAt.is_null())
        .filter(conversation::Column::UpdatedAt.lt(cutoff))
        .into_tuple::<(i32, DateTime<Utc>)>()
        .all(conn)
        .await?;
    let before = state.archived.len();
    for (id, updated) in rows {
        if updated >= cutoff
            || protected.contains(&id)
            || state.restored.get(&id).is_some_and(|at| *at >= cutoff)
        {
            continue;
        }
        state.archived.entry(id).or_insert(now);
        state.restored.remove(&id);
    }
    Ok(before != state.archived.len())
}

async fn archive(
    conn: &impl ConnectionTrait,
    state: &mut ArchiveState,
    ids: Vec<i32>,
) -> Result<bool, DbError> {
    let mut ids: Vec<_> = ids
        .into_iter()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    ids.retain(|id| !state.archived.contains_key(id));
    for batch in ids.chunks(crate::db::service::conversation_query::ID_BATCH_SIZE) {
        let valid = eligible()
            .select_only()
            .column(conversation::Column::Id)
            .filter(conversation::Column::Id.is_in(batch.iter().copied()))
            .into_tuple::<i32>()
            .all(conn)
            .await?;
        if valid.len() != batch.len() {
            return Err(invalid("Conversation is running or unavailable"));
        }
    }
    let now = Utc::now();
    for &id in &ids {
        state.restored.remove(&id);
        state.archived.insert(id, now);
    }
    Ok(!ids.is_empty())
}

fn restore(state: &mut ArchiveState, ids: Vec<i32>) -> bool {
    let before = state.archived.len();
    let now = Utc::now();
    for id in ids {
        if state.archived.remove(&id).is_some() {
            state.restored.insert(id, now);
        }
    }
    before != state.archived.len()
}

async fn change(
    conn: &impl ConnectionTrait,
    state: &mut ArchiveState,
    request: ArchiveRequest,
) -> Result<bool, DbError> {
    match request {
        ArchiveRequest::Read => Ok(false),
        ArchiveRequest::SetDays { days } => {
            if !matches!(days, NEVER | DEFAULT_DAYS | 60 | 180) {
                return Err(invalid("Unsupported archive period"));
            }
            let changed = state.days != days;
            state.days = days;
            Ok(sweep(conn, state).await? || changed)
        }
        ArchiveRequest::Sweep => sweep(conn, state).await,
        ArchiveRequest::Archive { ids } => archive(conn, state, ids).await,
        ArchiveRequest::Restore { ids } => Ok(restore(state, ids)),
    }
}

pub async fn execute(
    conn: &DatabaseConnection,
    emitter: &EventEmitter,
    request: ArchiveRequest,
) -> Result<ArchiveState, DbError> {
    if matches!(request, ArchiveRequest::Read) {
        return load(conn).await;
    }
    let tx = crate::db::begin_sqlite_write(conn).await?;
    let mut state = load(&tx).await?;
    let changed = change(&tx, &mut state, request).await?;
    if changed {
        let value =
            serde_json::to_string(&state).map_err(|_| invalid("Cannot encode archive metadata"))?;
        metadata::upsert_value(&tx, KEY, &value).await?;
    }
    tx.commit().await?;
    if changed {
        tracing::info!(
            days = state.days,
            count = state.archived.len(),
            "[conversation-archive] saved"
        );
        emit_event(emitter, EVENT, ());
    }
    Ok(state)
}
