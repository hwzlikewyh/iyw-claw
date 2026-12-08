use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ActiveValue::NotSet, ColumnTrait, ConnectionTrait, DatabaseConnection,
    EntityTrait, QueryFilter, QueryOrder, Set,
};

use crate::db::entities::{conversation, conversation_session_segment as segment};
use crate::db::error::DbError;

pub const MODE_ROOT: &str = "root";
pub const MODE_FULL_FORK: &str = "full_fork";
pub const MODE_CONTINUATION: &str = "continuation";
pub const STATUS_PENDING: &str = "pending";
pub const STATUS_ACTIVE: &str = "active";
pub const STATUS_CLOSED: &str = "closed";
pub const STATUS_FAILED: &str = "failed";

pub async fn list_for_conversation(
    conn: &DatabaseConnection,
    conversation_id: i32,
) -> Result<Vec<segment::Model>, DbError> {
    Ok(segment::Entity::find()
        .filter(segment::Column::ConversationId.eq(conversation_id))
        .order_by_asc(segment::Column::Ordinal)
        .all(conn)
        .await?)
}

/// 原生分叉包含源会话到编辑点的历史。替换对应的源段，保留更早的独立续聊段。
pub async fn visible_history(
    conn: &DatabaseConnection,
    summary: &crate::models::DbConversationSummary,
) -> Result<Vec<segment::Model>, DbError> {
    let mut segments = list_for_conversation(conn, summary.id).await?;
    segments.retain(|s| s.external_id.is_some());
    let Some(end) = segments
        .iter()
        .rposition(|s| s.external_id == summary.external_id)
    else {
        return Ok(Vec::new());
    };
    segments.truncate(end + 1);
    if segments.iter().any(|s| {
        s.history_mode == MODE_CONTINUATION && s.recovery_attempt_id.starts_with("transition:")
    }) {
        let legacy = legacy_forks(conn, summary.id).await?;
        for segment in &mut segments {
            if legacy.contains(&segment.id) {
                segment.history_mode = MODE_FULL_FORK.into();
            }
        }
    }
    let replaced: std::collections::HashSet<_> = segments
        .iter()
        .filter(|s| s.history_mode == MODE_FULL_FORK)
        .filter_map(|s| s.predecessor_id)
        .collect();
    segments.retain(|s| !replaced.contains(&s.id));
    Ok(segments)
}

// 0.1.428 的分叉事务为父原生会话创建了独立的同目录会话行，续聊恢复没有这条记录。
async fn legacy_forks(
    conn: &DatabaseConnection,
    conversation_id: i32,
) -> Result<std::collections::HashSet<i32>, DbError> {
    let statement = sea_orm::Statement::from_sql_and_values(
        sea_orm::DbBackend::Sqlite,
        r#"
        SELECT child.id FROM conversation_session_segment child
        JOIN conversation_session_segment parent ON parent.id = child.predecessor_id
        JOIN conversation active ON active.id = child.conversation_id
        WHERE child.conversation_id = ? AND parent.conversation_id = active.id
          AND child.history_mode = 'continuation'
          AND child.recovery_attempt_id = 'transition:' || active.id || ':' || child.external_id
          AND EXISTS (SELECT 1 FROM conversation sibling
                      WHERE sibling.id > active.id AND sibling.folder_id = active.folder_id
                        AND sibling.agent_type = parent.agent_type AND sibling.parent_id IS NULL
                        AND sibling.external_id = parent.external_id AND sibling.title_summary_attempted = 1)
    "#,
        [conversation_id.into()],
    );
    conn.query_all_raw(statement)
        .await?
        .into_iter()
        .map(|row| row.try_get("", "id").map_err(Into::into))
        .collect()
}

pub async fn ensure_edit_source(
    conn: &DatabaseConnection, conversation_id: i32, source: &str,
) -> Result<(), DbError> {
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let row = conversation::Entity::find_by_id(conversation_id)
        .one(&txn).await?.ok_or_else(|| DbError::NotFound(format!("conversation {conversation_id}")))?;
    if row.external_id.as_deref() != Some(source) {
        return Err(DbError::Validation("conversation changed before editing".into()));
    }
    // 旧版显式分叉的副本可能通过另一行的历史段持有同一个原生 ID。
    let known = segment::Entity::find().filter(segment::Column::ExternalId.eq(source))
        .filter(segment::Column::AgentType.eq(row.agent_type)).one(&txn).await?;
    if known.is_none() {
        ensure_active(&txn, conversation_id, source).await?;
    }
    txn.commit().await?;
    Ok(())
}

pub async fn ensure_active<C: ConnectionTrait>(
    conn: &C,
    conversation_id: i32,
    external_id: &str,
) -> Result<(), DbError> {
    if let Some(active) = active_segment(conn, conversation_id).await? {
        return require_external_id(&active, external_id);
    }
    insert_root_if_absent(conn, conversation_id, external_id).await?;
    let active = active_segment(conn, conversation_id)
        .await?
        .ok_or_else(|| DbError::Migration("active conversation segment was not created".into()))?;
    require_external_id(&active, external_id)
}

pub async fn reserve_continuation(
    conn: &DatabaseConnection,
    conversation_id: i32,
    expected_external_id: &str,
    recovery_attempt_id: &str,
    context_digest: Option<&str>,
) -> Result<segment::Model, DbError> {
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let result = reserve_in_transaction(
        &txn,
        conversation_id,
        expected_external_id,
        recovery_attempt_id,
        context_digest,
    )
    .await;
    match result {
        Ok(model) => {
            txn.commit().await?;
            Ok(model)
        }
        Err(error) => {
            txn.rollback().await?;
            Err(error)
        }
    }
}

pub async fn fail_pending(
    conn: &DatabaseConnection,
    recovery_attempt_id: &str,
) -> Result<bool, DbError> {
    let result = segment::Entity::update_many()
        .col_expr(
            segment::Column::Status,
            sea_orm::sea_query::Expr::value(STATUS_FAILED),
        )
        .col_expr(
            segment::Column::ClosedAt,
            sea_orm::sea_query::Expr::value(Some(Utc::now())),
        )
        .filter(segment::Column::RecoveryAttemptId.eq(recovery_attempt_id))
        .filter(segment::Column::Status.eq(STATUS_PENDING))
        .exec(conn)
        .await?;
    Ok(result.rows_affected > 0)
}

async fn reserve_in_transaction<C: ConnectionTrait>(
    conn: &C,
    conversation_id: i32,
    expected_external_id: &str,
    recovery_attempt_id: &str,
    context_digest: Option<&str>,
) -> Result<segment::Model, DbError> {
    if let Some(existing) = segment_by_attempt(conn, recovery_attempt_id).await? {
        return Ok(existing);
    }
    if let Some(existing) = pending_segment(conn, conversation_id).await? {
        return Ok(existing);
    }
    let conversation = conversation::Entity::find_by_id(conversation_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("conversation {conversation_id}")))?;
    if conversation.external_id.as_deref() != Some(expected_external_id) {
        return Err(DbError::Validation(
            "conversation session changed before recovery was reserved".into(),
        ));
    }
    let active = active_segment(conn, conversation_id)
        .await?
        .ok_or_else(|| DbError::NotFound("active conversation session segment".into()))?;
    require_external_id(&active, expected_external_id)?;
    let model = segment::ActiveModel {
        id: NotSet,
        conversation_id: Set(conversation_id),
        agent_type: Set(active.agent_type.clone()),
        external_id: Set(None),
        ordinal: Set(active.ordinal + 1),
        predecessor_id: Set(Some(active.id)),
        history_mode: Set(MODE_CONTINUATION.into()),
        status: Set(STATUS_PENDING.into()),
        boundary_generation: Set(conversation.last_completed_turn_generation),
        recovery_attempt_id: Set(recovery_attempt_id.into()),
        context_digest: Set(context_digest.map(str::to_owned)),
        created_at: Set(Utc::now()),
        closed_at: Set(None),
    };
    Ok(model.insert(conn).await?)
}

async fn insert_root_if_absent<C: ConnectionTrait>(
    conn: &C,
    conversation_id: i32,
    external_id: &str,
) -> Result<(), DbError> {
    let row = conversation::Entity::find_by_id(conversation_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("conversation {conversation_id}")))?;
    let model = segment::ActiveModel {
        id: NotSet,
        conversation_id: Set(conversation_id),
        agent_type: Set(row.agent_type),
        external_id: Set(Some(external_id.into())),
        ordinal: Set(1),
        predecessor_id: Set(None),
        history_mode: Set(MODE_ROOT.into()),
        status: Set(STATUS_ACTIVE.into()),
        boundary_generation: Set(row.last_completed_turn_generation),
        recovery_attempt_id: Set(format!("bind:{conversation_id}:{external_id}")),
        context_digest: Set(None),
        created_at: Set(Utc::now()),
        closed_at: Set(None),
    };
    match model.insert(conn).await {
        Ok(_) => Ok(()),
        Err(_) if active_segment(conn, conversation_id).await?.is_some() => Ok(()),
        Err(error) => Err(error.into()),
    }
}

async fn active_segment<C: ConnectionTrait>(
    conn: &C,
    conversation_id: i32,
) -> Result<Option<segment::Model>, DbError> {
    Ok(segment::Entity::find()
        .filter(segment::Column::ConversationId.eq(conversation_id))
        .filter(segment::Column::Status.eq(STATUS_ACTIVE))
        .one(conn)
        .await?)
}

async fn segment_by_attempt<C: ConnectionTrait>(
    conn: &C,
    recovery_attempt_id: &str,
) -> Result<Option<segment::Model>, DbError> {
    Ok(segment::Entity::find()
        .filter(segment::Column::RecoveryAttemptId.eq(recovery_attempt_id))
        .one(conn)
        .await?)
}

async fn pending_segment<C: ConnectionTrait>(
    conn: &C,
    conversation_id: i32,
) -> Result<Option<segment::Model>, DbError> {
    Ok(segment::Entity::find()
        .filter(segment::Column::ConversationId.eq(conversation_id))
        .filter(segment::Column::Status.eq(STATUS_PENDING))
        .one(conn)
        .await?)
}

fn require_external_id(model: &segment::Model, external_id: &str) -> Result<(), DbError> {
    if model.external_id.as_deref() == Some(external_id) {
        return Ok(());
    }
    Err(DbError::Validation(
        "conversation session changed during recovery".into(),
    ))
}
