use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ActiveValue::NotSet, ColumnTrait, ConnectionTrait, DatabaseConnection,
    EntityTrait, IntoActiveModel, QueryFilter, QueryOrder, QuerySelect, Set,
};

use super::conversation_query;
use crate::db::entities::conversation::{ConversationKind, ConversationTitleSource};
use crate::db::entities::{conversation, folder};
use crate::db::error::DbError;
use crate::models::{AgentType, DbConversationSummary};

pub mod archive;
mod listing;
pub(crate) use listing::recent_memory_tasks;
pub use listing::{list_page, ConversationCursor, ConversationPage, ConversationPageRequest};

pub async fn create<C: ConnectionTrait>(
    conn: &C,
    folder_id: i32,
    agent_type: AgentType,
    title: Option<String>,
    git_branch: Option<String>,
) -> Result<conversation::Model, DbError> {
    create_inner(
        conn,
        folder_id,
        agent_type,
        title,
        git_branch,
        None,
        ConversationKind::Regular,
    )
    .await
}

/// Mirror of [`create`] for folderless chat-mode conversations: identical row
/// shape but `kind = 'chat'`, so the sidebar routes the row to its flat "Chat"
/// section. Callers must pair it with the hidden chat folder created in the
/// same flow (`create_chat_conversation_core`).
pub async fn create_chat(
    conn: &DatabaseConnection,
    folder_id: i32,
    agent_type: AgentType,
    title: Option<String>,
    git_branch: Option<String>,
) -> Result<conversation::Model, DbError> {
    create_inner(
        conn,
        folder_id,
        agent_type,
        title,
        git_branch,
        None,
        ConversationKind::Chat,
    )
    .await
}

pub async fn create_bot_group_session<C: ConnectionTrait>(
    conn: &C,
    folder_id: i32,
    agent_type: AgentType,
    title: Option<String>,
) -> Result<conversation::Model, DbError> {
    create_inner(
        conn,
        folder_id,
        agent_type,
        title,
        None,
        None,
        ConversationKind::BotGroup,
    )
    .await
}

/// Mirror of [`create`] plus optional delegation linkage. Used by the
/// multi-agent broker when spawning a child sub-session — populates
/// `parent_id` / `parent_tool_use_id` / `delegation_call_id` so the lifecycle
/// subscriber and frontend can rebuild the parent ↔ child binding without
/// inspecting the live broker state. `kind` follows the invariant
/// `delegate ⟺ parent_id set`.
pub async fn create_with_delegation(
    conn: &DatabaseConnection,
    folder_id: i32,
    agent_type: AgentType,
    title: Option<String>,
    git_branch: Option<String>,
    delegation: Option<crate::acp::delegation::spawner::DelegationLink>,
) -> Result<conversation::Model, DbError> {
    let kind = if delegation.is_some() {
        ConversationKind::Delegate
    } else {
        ConversationKind::Regular
    };
    create_inner(
        conn, folder_id, agent_type, title, git_branch, delegation, kind,
    )
    .await
}

async fn create_inner<C: ConnectionTrait>(
    conn: &C,
    folder_id: i32,
    agent_type: AgentType,
    title: Option<String>,
    git_branch: Option<String>,
    delegation: Option<crate::acp::delegation::spawner::DelegationLink>,
    kind: ConversationKind,
) -> Result<conversation::Model, DbError> {
    let at_str = serde_json::to_value(agent_type)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default();
    let now = Utc::now();
    let (parent_id, parent_tool_use_id, delegation_call_id) = match delegation {
        Some(link) => (
            Some(link.parent_conversation_id),
            Some(link.parent_tool_use_id),
            Some(link.delegation_call_id),
        ),
        None => (None, None, None),
    };
    let model = conversation::ActiveModel {
        id: NotSet,
        folder_id: Set(folder_id),
        title: Set(title),
        title_locked: Set(false),
        title_source: Set(ConversationTitleSource::UserFallback),
        title_summary_attempted: Set(false),
        agent_type: Set(at_str),
        status: Set(conversation::ConversationStatus::InProgress),
        kind: Set(kind),
        model: Set(None),
        git_branch: Set(git_branch),
        external_id: Set(None),
        parent_id: Set(parent_id),
        parent_tool_use_id: Set(parent_tool_use_id),
        delegation_call_id: Set(delegation_call_id),
        message_count: Set(0),
        last_completed_turn_generation: Set(0),
        created_at: Set(now),
        updated_at: Set(now),
        deleted_at: Set(None),
        pinned_at: Set(None),
    };
    Ok(model.insert(conn).await?)
}

/// Advance the persisted host-turn marker without allowing an older
/// completion to overwrite a newer one.
pub async fn mark_completed_turn_generation(
    conn: &DatabaseConnection,
    conversation_id: i32,
    turn_generation: i64,
) -> Result<bool, DbError> {
    use sea_orm::sea_query::Expr;

    let result = conversation::Entity::update_many()
        .col_expr(
            conversation::Column::LastCompletedTurnGeneration,
            Expr::value(turn_generation),
        )
        .col_expr(conversation::Column::UpdatedAt, Expr::value(Utc::now()))
        .filter(conversation::Column::Id.eq(conversation_id))
        .filter(conversation::Column::LastCompletedTurnGeneration.lt(turn_generation))
        .exec(conn)
        .await?;
    Ok(result.rows_affected > 0)
}

pub async fn update_status(
    conn: &DatabaseConnection,
    conversation_id: i32,
    status: conversation::ConversationStatus,
) -> Result<(), DbError> {
    use sea_orm::sea_query::Expr;
    let result = conversation::Entity::update_many()
        .col_expr(conversation::Column::Status, Expr::value(status))
        .col_expr(conversation::Column::UpdatedAt, Expr::value(Utc::now()))
        .filter(conversation::Column::Id.eq(conversation_id))
        .exec(conn)
        .await?;
    require_updated(result.rows_affected, conversation_id)
}

/// Conditional status transition (CAS): write `new_status` only if the row's
/// current `status` equals `expected`. Returns `true` when the row was
/// updated. Used by the lifecycle subscriber on disconnect/error so a
/// concurrent user-driven `completed` (or a prior `pending_review` from
/// `TurnComplete`) cannot be silently overwritten.
pub async fn update_status_if(
    conn: &DatabaseConnection,
    conversation_id: i32,
    expected: conversation::ConversationStatus,
    new_status: conversation::ConversationStatus,
) -> Result<bool, DbError> {
    use sea_orm::sea_query::Expr;
    let query = conversation::Entity::update_many()
        .col_expr(conversation::Column::Status, Expr::value(new_status))
        .col_expr(conversation::Column::UpdatedAt, Expr::value(Utc::now()))
        .filter(conversation::Column::Id.eq(conversation_id))
        .filter(conversation::Column::Status.eq(expected));
    let result = crate::db::retry_sqlite_maintenance("conversation_status_cas", || async {
        query.clone().exec(conn).await.map_err(DbError::from)
    })
    .await?;
    Ok(result.rows_affected > 0)
}

/// Pin or unpin a conversation. Sets `pinned_at = now()` when pinning, `NULL`
/// when unpinning. Only the `pinned_at` column is written — `updated_at` is
/// deliberately left untouched (SeaORM updates only the `Set` field), because
/// pinning is a view preference, not conversation activity, and must not float
/// the row to the top of a recency-sorted sidebar (same reasoning as automatic
/// title refreshes). The sidebar's "Pinned" section orders by `pinned_at`
/// descending, so a freshly pinned conversation jumps to the top.
pub async fn update_pin(
    conn: &DatabaseConnection,
    conversation_id: i32,
    pinned: bool,
) -> Result<(), DbError> {
    use sea_orm::sea_query::Expr;
    let result = conversation::Entity::update_many()
        .col_expr(
            conversation::Column::PinnedAt,
            Expr::value(pinned.then(Utc::now)),
        )
        .filter(conversation::Column::Id.eq(conversation_id))
        .exec(conn)
        .await?;
    require_updated(result.rows_affected, conversation_id)
}

pub async fn update_external_id(
    conn: &DatabaseConnection,
    conversation_id: i32,
    external_id: String,
) -> Result<(), DbError> {
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let result = super::conversation_session_segment_transition::replace_alias(
        &txn,
        conversation_id,
        &external_id,
    )
    .await;
    match result {
        Ok(()) => txn.commit().await.map_err(Into::into),
        Err(error) => {
            txn.rollback().await?;
            Err(error)
        }
    }
}

/// Persist an Agent session id only while the row still contains the value
/// this connection was launched to resume. Repeating the same write is allowed
/// so multiple subscribers can consume one `SessionStarted` event safely.
pub async fn update_external_id_if_matches(
    conn: &DatabaseConnection,
    conversation_id: i32,
    expected_external_id: Option<&str>,
    external_id: &str,
) -> Result<bool, DbError> {
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let result = super::conversation_session_segment_transition::persist(
        &txn,
        conversation_id,
        expected_external_id,
        external_id,
    )
    .await;
    match result {
        Ok(true) => {
            txn.commit().await?;
            Ok(true)
        }
        Ok(false) => {
            txn.rollback().await?;
            Ok(false)
        }
        Err(error) => {
            txn.rollback().await?;
            Err(error)
        }
    }
}

pub async fn clear_external_id(
    conn: &DatabaseConnection,
    conversation_id: i32,
) -> Result<(), DbError> {
    use sea_orm::sea_query::Expr;

    conversation::Entity::update_many()
        .col_expr(
            conversation::Column::ExternalId,
            Expr::value(Option::<String>::None),
        )
        .col_expr(conversation::Column::UpdatedAt, Expr::value(Utc::now()))
        .filter(conversation::Column::Id.eq(conversation_id))
        .filter(conversation::Column::DeletedAt.is_null())
        .exec(conn)
        .await?;
    Ok(())
}

/// Clear an external Agent session id only when it is still the expected one.
///
/// Recovery failures can arrive after a newer connection has already stored a
/// replacement session id. Keeping the expected id in the predicate makes the
/// cleanup compare-and-swap safe and prevents a late failure from disconnecting
/// the newer session at the database layer.
pub async fn clear_external_id_if_matches(
    conn: &DatabaseConnection,
    conversation_id: i32,
    expected_external_id: &str,
) -> Result<bool, DbError> {
    use sea_orm::sea_query::Expr;

    let result = conversation::Entity::update_many()
        .col_expr(
            conversation::Column::ExternalId,
            Expr::value(Option::<String>::None),
        )
        .col_expr(conversation::Column::UpdatedAt, Expr::value(Utc::now()))
        .filter(conversation::Column::Id.eq(conversation_id))
        .filter(conversation::Column::ExternalId.eq(expected_external_id))
        .filter(conversation::Column::DeletedAt.is_null())
        .exec(conn)
        .await?;
    Ok(result.rows_affected > 0)
}

/// Persist the model name used in a conversation. Called by the lifecycle
/// subscriber when `TurnComplete` fires so each conversation row remembers
/// the model that was active during its turns. `None` clears the field.
/// Uses `update_many` for a direct column-level UPDATE (no round-trip fetch).
pub async fn update_model(
    conn: &DatabaseConnection,
    conversation_id: i32,
    model: Option<String>,
) -> Result<(), DbError> {
    use sea_orm::sea_query::Expr;

    conversation::Entity::update_many()
        .col_expr(conversation::Column::Model, Expr::value(model))
        .col_expr(conversation::Column::UpdatedAt, Expr::value(Utc::now()))
        .filter(conversation::Column::Id.eq(conversation_id))
        .filter(conversation::Column::DeletedAt.is_null())
        .exec(conn)
        .await?;
    Ok(())
}

pub async fn soft_delete(conn: &DatabaseConnection, conversation_id: i32) -> Result<(), DbError> {
    use sea_orm::sea_query::Expr;
    let txn = crate::db::begin_sqlite_write(conn).await?;
    super::bot_group_service::stop_for_parent(&txn, conversation_id).await?;
    let result = conversation::Entity::update_many()
        .col_expr(conversation::Column::DeletedAt, Expr::value(Utc::now()))
        .filter(conversation::Column::Id.eq(conversation_id))
        .filter(conversation::Column::DeletedAt.is_null())
        .exec(&txn)
        .await?;
    require_updated(result.rows_affected, conversation_id)?;
    txn.commit().await?;
    crate::acp::capability_policy::notify_runtime_policy_change();
    Ok(())
}

fn require_updated(rows: u64, conversation_id: i32) -> Result<(), DbError> {
    if rows == 0 {
        return Err(DbError::Migration(format!(
            "Conversation not found: {conversation_id}"
        )));
    }
    Ok(())
}

fn parse_agent_type(s: &str) -> AgentType {
    match serde_json::from_value(serde_json::Value::String(s.to_string())) {
        Ok(at) => at,
        Err(_) => {
            // DB has a value the enum does not recognise (manual edit or removed variant).
            // Fall back to ClaudeCode so the row stays readable, but log so resume-as-wrong-agent
            // regressions are traceable.
            tracing::warn!(
                "[conversation_service] unknown agent_type {s:?} in DB, falling back to ClaudeCode"
            );
            AgentType::ClaudeCode
        }
    }
}

fn conv_to_summary(r: conversation::Model) -> DbConversationSummary {
    let status = serde_json::to_value(&r.status)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_else(|| format!("{:?}", r.status));
    DbConversationSummary {
        id: r.id,
        folder_id: r.folder_id,
        title: r.title,
        title_locked: r.title_locked,
        title_source: r.title_source,
        agent_type: parse_agent_type(&r.agent_type),
        status,
        kind: r.kind.clone(),
        model: r.model,
        git_branch: r.git_branch,
        external_id: r.external_id,
        message_count: r.message_count as u32,
        // Pure mapper: `child_count` is backfilled by `fill_child_counts` over
        // the returned set, never queried per-row here.
        child_count: 0,
        created_at: r.created_at,
        updated_at: r.updated_at,
        pinned_at: r.pinned_at,
        parent_id: r.parent_id,
        parent_tool_use_id: r.parent_tool_use_id,
        delegation_call_id: r.delegation_call_id,
    }
}

/// Backfill each summary's `child_count` with its number of direct, non-deleted
/// delegation children using bounded `GROUP BY` batches (never per-row).
/// `child_count > 0` iff `list_children` would return rows
/// (same `parent_id == id AND deleted_at IS NULL` predicate), so the sidebar
/// chevron neither expands to nothing nor hides a real subtree. No-op on an
/// empty slice (avoids an `IN ()`).
async fn fill_child_counts(
    conn: &DatabaseConnection,
    summaries: &mut [DbConversationSummary],
) -> Result<(), DbError> {
    for chunk in summaries.chunks_mut(conversation_query::ID_BATCH_SIZE) {
        fill_child_count_batch(conn, chunk).await?;
    }
    Ok(())
}

async fn fill_child_count_batch(
    conn: &DatabaseConnection,
    summaries: &mut [DbConversationSummary],
) -> Result<(), DbError> {
    let pairs: Vec<(Option<i32>, i64)> = conversation::Entity::find()
        .select_only()
        .column(conversation::Column::ParentId)
        .column_as(conversation::Column::Id.count(), "cnt")
        .filter(conversation::Column::ParentId.is_in(summaries.iter().map(|s| s.id)))
        .filter(conversation::Column::DeletedAt.is_null())
        .group_by(conversation::Column::ParentId)
        .into_tuple()
        .all(conn)
        .await?;
    let mut counts: std::collections::HashMap<i32, u32> =
        std::collections::HashMap::with_capacity(pairs.len());
    for (parent_id, cnt) in pairs {
        if let Some(pid) = parent_id {
            counts.insert(pid, std::cmp::Ord::max(cnt, 0) as u32);
        }
    }
    for s in summaries.iter_mut() {
        s.child_count = counts.get(&s.id).copied().unwrap_or(0);
    }
    Ok(())
}

pub async fn get_by_id(
    conn: &DatabaseConnection,
    conversation_id: i32,
) -> Result<DbConversationSummary, DbError> {
    let conv = conversation::Entity::find_by_id(conversation_id)
        .filter(conversation::Column::DeletedAt.is_null())
        .one(conn)
        .await?
        .ok_or_else(|| DbError::Migration(format!("Conversation not found: {conversation_id}")))?;

    let mut summary = conv_to_summary(conv);
    fill_child_counts(conn, std::slice::from_mut(&mut summary)).await?;
    Ok(summary)
}

pub async fn bind_delegation_parent_tool_call(
    conn: &DatabaseConnection,
    conversation_id: i32,
    parent_conversation_id: i32,
    delegation_call_id: &str,
    parent_tool_use_id: &str,
) -> Result<bool, DbError> {
    let Some(row) = conversation::Entity::find_by_id(conversation_id)
        .filter(conversation::Column::DeletedAt.is_null())
        .one(conn)
        .await?
    else {
        return Ok(false);
    };
    if row.parent_id != Some(parent_conversation_id)
        || row.delegation_call_id.as_deref() != Some(delegation_call_id)
    {
        return Ok(false);
    }
    if row.parent_tool_use_id.as_deref() == Some(parent_tool_use_id) {
        return Ok(true);
    }
    let mut active = row.into_active_model();
    active.parent_tool_use_id = Set(Some(parent_tool_use_id.to_string()));
    active.updated_at = Set(Utc::now());
    active.update(conn).await?;
    Ok(true)
}

/// Look up a child conversation by its `delegation_call_id` (the broker's
/// `task_id`). Returns `Ok(None)` when no row matches — used by the broker's
/// `ChildStatusLookup` DB fallback to recover a delegation task's terminal
/// status after its in-memory result was evicted from the completed-cache.
/// Unlike [`get_by_id`] this never errors hard on "not found": a missing row
/// is a legitimate "unknown task" answer.
pub async fn get_by_delegation_call_id(
    conn: &DatabaseConnection,
    delegation_call_id: &str,
) -> Result<Option<DbConversationSummary>, DbError> {
    let conv = conversation::Entity::find()
        .filter(conversation::Column::DelegationCallId.eq(delegation_call_id))
        .filter(conversation::Column::DeletedAt.is_null())
        .one(conn)
        .await?;
    Ok(conv.map(conv_to_summary))
}

/// Resolve a persisted Agent session to its workspace. This is only used when
/// a resume caller omits `working_dir`; new sessions never get an implicit cwd.
pub async fn find_folder_path_by_external_id(
    conn: &DatabaseConnection,
    external_id: &str,
    agent_type: AgentType,
) -> Result<Option<String>, DbError> {
    let agent_type = serde_json::to_value(agent_type)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default();
    let direct = conversation::Entity::find()
        .filter(conversation::Column::ExternalId.eq(external_id))
        .filter(conversation::Column::AgentType.eq(agent_type.clone()))
        .filter(conversation::Column::DeletedAt.is_null())
        .find_also_related(folder::Entity)
        .one(conn)
        .await?;
    if let Some(path) = direct
        .and_then(|(_, folder)| folder)
        .filter(|folder| folder.deleted_at.is_none())
        .map(|folder| folder.path)
    {
        return Ok(Some(path));
    }
    let Some(conversation_id) =
        find_segment_conversation_id(conn, external_id, &agent_type).await?
    else {
        return Ok(None);
    };
    Ok(conversation::Entity::find_by_id(conversation_id)
        .find_also_related(folder::Entity)
        .one(conn)
        .await?
        .and_then(|(_, folder)| folder)
        .filter(|folder| folder.deleted_at.is_none())
        .map(|folder| folder.path))
}

/// Resolve the database conversation id for a persisted Agent session.
/// `external_id` is scoped by Agent type, so both fields are required.
pub async fn find_id_by_external_id(
    conn: &DatabaseConnection,
    external_id: &str,
    agent_type: AgentType,
) -> Result<Option<i32>, DbError> {
    let agent_type = serde_json::to_value(agent_type)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default();
    let direct = conversation::Entity::find()
        .select_only()
        .column(conversation::Column::Id)
        .filter(conversation::Column::ExternalId.eq(external_id))
        .filter(conversation::Column::AgentType.eq(agent_type.clone()))
        .filter(conversation::Column::DeletedAt.is_null())
        .into_tuple::<i32>()
        .one(conn)
        .await?;
    match direct {
        Some(id) => Ok(Some(id)),
        None => find_segment_conversation_id(conn, external_id, &agent_type).await,
    }
}

async fn find_segment_conversation_id(
    conn: &DatabaseConnection,
    external_id: &str,
    agent_type: &str,
) -> Result<Option<i32>, DbError> {
    use crate::db::entities::conversation_session_segment as segment;

    Ok(segment::Entity::find()
        .select_only()
        .column(segment::Column::ConversationId)
        .filter(segment::Column::ExternalId.eq(external_id))
        .filter(segment::Column::AgentType.eq(agent_type))
        .into_tuple::<i32>()
        .one(conn)
        .await?)
}

/// Validate a caller-provided conversation id against the persisted Agent
/// type and, when available, its Agent session id. A newly-created row may
/// still have a NULL `external_id` until the first prompt binds it.
pub async fn find_id_by_identity(
    conn: &DatabaseConnection,
    conversation_id: i32,
    external_id: Option<&str>,
    agent_type: AgentType,
) -> Result<Option<i32>, DbError> {
    let agent_type = serde_json::to_value(agent_type)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default();
    let mut query = conversation::Entity::find()
        .select_only()
        .column(conversation::Column::Id)
        .filter(conversation::Column::Id.eq(conversation_id))
        .filter(conversation::Column::AgentType.eq(agent_type))
        .filter(conversation::Column::DeletedAt.is_null());
    if let Some(external_id) = external_id.filter(|value| !value.trim().is_empty()) {
        let external_match = sea_orm::Condition::any()
            .add(conversation::Column::ExternalId.eq(external_id))
            .add(conversation::Column::ExternalId.is_null());
        query = query.filter(external_match);
    }
    Ok(query.into_tuple::<i32>().one(conn).await?)
}

/// Resolve the folder that owns a persisted conversation without hydrating the
/// full sidebar summary. ACP connection startup uses this to bind its durable
/// input worker before the first prompt arrives.
pub async fn find_folder_id(
    conn: &DatabaseConnection,
    conversation_id: i32,
) -> Result<Option<i32>, DbError> {
    Ok(conversation::Entity::find_by_id(conversation_id)
        .select_only()
        .column(conversation::Column::FolderId)
        .filter(conversation::Column::DeletedAt.is_null())
        .into_tuple::<i32>()
        .one(conn)
        .await?)
}

pub async fn list_by_folder(
    conn: &DatabaseConnection,
    folder_id: i32,
    agent_type: Option<AgentType>,
    search: Option<String>,
    sort_by: Option<String>,
    status: Option<String>,
) -> Result<Vec<DbConversationSummary>, DbError> {
    let mut query = conversation::Entity::find()
        .filter(conversation::Column::FolderId.eq(folder_id))
        .filter(conversation::Column::Kind.ne(ConversationKind::BotGroup))
        .filter(conversation::Column::DeletedAt.is_null());

    // Keep automation-owned run conversations out of every ordinary history
    // query, including folder-scoped callers. The automation detail view loads
    // them explicitly by id from the run record.
    query = query.filter(conversation_query::non_automation());

    // Filter by agent_type
    if let Some(ref at) = agent_type {
        let at_str = serde_json::to_value(at)
            .ok()
            .and_then(|v| v.as_str().map(String::from))
            .unwrap_or_default();
        query = query.filter(conversation::Column::AgentType.eq(at_str));
    }

    // Search by title
    if let Some(ref s) = search {
        if !s.is_empty() {
            query = query.filter(conversation::Column::Title.contains(s));
        }
    }

    // Filter by status
    if let Some(ref st) = status {
        if let Ok(status_enum) = serde_json::from_value::<conversation::ConversationStatus>(
            serde_json::Value::String(st.clone()),
        ) {
            query = query.filter(conversation::Column::Status.eq(status_enum));
        }
    }

    // Sort
    query = match sort_by.as_deref() {
        Some("oldest") => query.order_by_asc(conversation::Column::CreatedAt),
        _ => query.order_by_desc(conversation::Column::CreatedAt),
    };

    let rows = query.all(conn).await?;

    let mut summaries: Vec<DbConversationSummary> = rows.into_iter().map(conv_to_summary).collect();
    fill_child_counts(conn, &mut summaries).await?;

    Ok(summaries)
}

/// List conversations across folders. When `folder_ids` is `None`, queries all
/// When `folder_ids` is provided, results are scoped to that set. Otherwise
/// returns conversations across every non-deleted folder (open or not).
///
/// `include_children` controls visibility of delegation sub-sessions. When
/// `false` (the default for the top-level list), rows whose `parent_id` is
/// non-null are filtered out — they belong to their parent's tool-call view,
/// not the workspace conversation list. Rows with `kind = 'loop'` are always
/// excluded — they belong to their owning workbench rather than the chat list.
pub async fn list_all(
    conn: &DatabaseConnection,
    folder_ids: Option<Vec<i32>>,
    agent_type: Option<AgentType>,
    search: Option<String>,
    sort_by: Option<String>,
    status: Option<String>,
    include_children: bool,
) -> Result<Vec<DbConversationSummary>, DbError> {
    let request = ConversationPageRequest {
        folder_ids,
        agent_type,
        search,
        sort_by,
        status,
        include_children,
        ..Default::default()
    };
    let query = listing::query(&request);
    let query = match request.sort_by.as_deref() {
        Some("oldest") => query.order_by_asc(conversation::Column::UpdatedAt),
        _ => query.order_by_desc(conversation::Column::UpdatedAt),
    };

    let rows = query.all(conn).await?;
    let mut summaries: Vec<DbConversationSummary> = rows.into_iter().map(conv_to_summary).collect();
    fill_child_counts(conn, &mut summaries).await?;
    Ok(summaries)
}

/// List delegation children of a single parent conversation, newest first.
/// Returns rows where `parent_id == parent_conversation_id`. Soft-deleted
/// children are filtered out so a removed sub-session stays hidden in the
/// parent's tool-call view too.
pub async fn list_children(
    conn: &DatabaseConnection,
    parent_conversation_id: i32,
) -> Result<Vec<DbConversationSummary>, DbError> {
    let rows = conversation::Entity::find()
        .filter(conversation::Column::ParentId.eq(parent_conversation_id))
        .filter(conversation::Column::DeletedAt.is_null())
        .order_by_desc(conversation::Column::CreatedAt)
        .order_by_desc(conversation::Column::Id)
        .all(conn)
        .await?;
    let mut summaries: Vec<DbConversationSummary> = rows.into_iter().map(conv_to_summary).collect();
    fill_child_counts(conn, &mut summaries).await?;
    Ok(summaries)
}
