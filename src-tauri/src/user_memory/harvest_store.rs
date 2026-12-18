use chrono::{Duration, Utc};
use sea_orm::{ConnectionTrait, DatabaseConnection, QueryResult};

use super::harvest::{
    MemoryHarvestRequest, UserMemoryHarvestFailureKind, UserMemoryHarvestRescanResult,
    UserMemoryHarvestStatus, UserMemoryHarvestSubmitResult, USER_MEMORY_HARVEST_MAX_QUEUED,
    USER_MEMORY_HARVEST_MAX_RETRIES,
};
use super::harvest_store_sql::{agent_name, execute, query_all, query_one};
use super::index_checkpoint::database_error;
use crate::app_error::AppCommandError;

pub(super) enum StoreOutcome {
    Proposed {
        candidate_ids: Vec<String>,
        experience_ids: Vec<String>,
    },
    Noop(String),
    Failed {
        kind: UserMemoryHarvestFailureKind,
        detail: String,
        retryable: bool,
    },
}

pub(super) async fn recover_interrupted(conn: &DatabaseConnection) -> Result<(), AppCommandError> {
    execute(
        conn,
        "UPDATE memory_harvest_outbox SET state = 'queued', updated_at = ? WHERE state = 'extracting'",
        [Utc::now().to_rfc3339().into()],
    )
    .await
    .map(|_| ())
}

pub(super) async fn submit(
    conn: &DatabaseConnection,
    request: &MemoryHarvestRequest,
    scope: &str,
) -> Result<UserMemoryHarvestSubmitResult, AppCommandError> {
    // 去重、队列容量和插入必须看到同一份可写快照。
    let txn = crate::db::begin_sqlite_write(conn).await?;
    if find_state(&txn, &request.dedup_key()).await?.is_some() {
        let total = pending_count(&txn, scope).await?;
        txn.rollback().await.map_err(database_error)?;
        return Ok(UserMemoryHarvestSubmitResult {
            enqueued: false,
            duplicate: true,
            queued_total: total,
        });
    }
    let pending = pending_count(&txn, scope).await?;
    if pending >= USER_MEMORY_HARVEST_MAX_QUEUED as u32 {
        txn.rollback().await.map_err(database_error)?;
        return Err(AppCommandError::invalid_input(
            "User memory harvest queue is full",
        ));
    }
    insert_request(&txn, request).await?;
    txn.commit().await.map_err(database_error)?;
    Ok(UserMemoryHarvestSubmitResult {
        enqueued: true,
        duplicate: false,
        queued_total: pending.saturating_add(1),
    })
}

pub(super) async fn status(
    conn: &DatabaseConnection,
    scope: &str,
) -> Result<UserMemoryHarvestStatus, AppCommandError> {
    let rows = query_all(
        conn,
        owned_harvest!(
            "SELECT state, COUNT(*) AS count FROM memory_harvest_outbox WHERE",
            "GROUP BY state"
        ),
        [scope.into()],
    )
    .await?;
    let mut status = UserMemoryHarvestStatus::default();
    for row in rows {
        let state: String = row.try_get("", "state").map_err(database_error)?;
        let count: i64 = row.try_get("", "count").map_err(database_error)?;
        status.set_count(&state, count.max(0) as u32);
    }
    status.backlog = status.queued + status.extracting + status.failed;
    let latest = query_one(
        conn,
        owned_harvest!("SELECT MAX(submitted_at) AS last_harvest_at, MAX(CASE WHEN state = 'proposed' THEN processed_at END) AS last_success_write_at, MAX(CASE WHEN state IN ('failed','dead') THEN processed_at END) AS last_failure_at FROM memory_harvest_outbox WHERE",""),
        [scope.into()],
    )
    .await?;
    if let Some(row) = latest {
        status.last_harvest_at = row.try_get("", "last_harvest_at").ok();
        status.last_success_write_at = row.try_get("", "last_success_write_at").ok();
        status.last_failure_at = row.try_get("", "last_failure_at").ok();
    }
    Ok(status)
}

pub(super) async fn available_slots(
    conn: &DatabaseConnection,
    scope: &str,
) -> Result<usize, AppCommandError> {
    Ok(USER_MEMORY_HARVEST_MAX_QUEUED.saturating_sub(pending_count(conn, scope).await? as usize))
}

pub(super) async fn rescan(
    conn: &DatabaseConnection,
    execute_update: bool,
    scope: &str,
) -> Result<UserMemoryHarvestRescanResult, AppCommandError> {
    super::harvest_rescan::rescan(conn, execute_update, scope).await
}

pub(super) async fn recoverable(
    conn: &DatabaseConnection,
    scope: &str,
) -> Result<Vec<MemoryHarvestRequest>, AppCommandError> {
    query_all(
        conn,
        owned_harvest!("SELECT * FROM memory_harvest_outbox WHERE","AND (state IN ('queued','extracting') OR (state = 'failed' AND attempts < ? AND (next_attempt_at IS NULL OR next_attempt_at <= ?))) ORDER BY id LIMIT 32"),
        [scope.into(),i64::from(USER_MEMORY_HARVEST_MAX_RETRIES).into(), Utc::now().to_rfc3339().into()],
    )
    .await?
    .into_iter()
    .map(decode_request)
        .collect()
}

pub(super) async fn next_retry_delay(
    conn: &DatabaseConnection,
    scope: &str,
) -> Result<Option<std::time::Duration>, AppCommandError> {
    let row = query_one(
        conn,
        owned_harvest!("SELECT MIN(next_attempt_at) AS next_attempt_at FROM memory_harvest_outbox WHERE state = 'failed' AND attempts < ? AND next_attempt_at IS NOT NULL AND",""),
        [i64::from(USER_MEMORY_HARVEST_MAX_RETRIES).into(),scope.into()],
    )
    .await?;
    let Some(value) = row.and_then(|row| row.try_get::<String>("", "next_attempt_at").ok()) else {
        return Ok(None);
    };
    let Ok(next) = chrono::DateTime::parse_from_rfc3339(&value) else {
        return Ok(Some(std::time::Duration::ZERO));
    };
    Ok((next.with_timezone(&Utc) - Utc::now())
        .to_std()
        .ok()
        .or(Some(std::time::Duration::ZERO)))
}

pub(super) async fn claim(
    conn: &DatabaseConnection,
    dedup_key: &str,
) -> Result<bool, AppCommandError> {
    execute(
        conn,
        "UPDATE memory_harvest_outbox SET state = 'extracting', attempts = attempts + 1, updated_at = ? WHERE dedup_key = ? AND state NOT IN ('proposed','noop','dead')",
        [Utc::now().to_rfc3339().into(), dedup_key.to_string().into()],
    )
    .await
    .map(|result| result.rows_affected() == 1)
}

pub(super) async fn finish(
    conn: &DatabaseConnection,
    dedup_key: &str,
    elapsed_ms: u64,
    outcome: StoreOutcome,
) -> Result<(), AppCommandError> {
    let now = Utc::now().to_rfc3339();
    let (state, failure_kind, failure_detail, noop_reason, candidate_ids, experience_ids) =
        outcome_fields(conn, dedup_key, outcome).await?;
    execute(
        conn,
        "UPDATE memory_harvest_outbox SET state = ?, failure_kind = ?, failure_detail = ?, noop_reason = ?, candidate_ids = ?, experience_ids = ?, processed_at = ?, processing_ms = ?, next_attempt_at = CASE WHEN ? = 'failed' THEN ? ELSE NULL END, updated_at = ? WHERE dedup_key = ? AND state = 'extracting'",
        [
            state.clone().into(), failure_kind.into(), failure_detail.into(), noop_reason.into(),
            candidate_ids.into(), experience_ids.into(), now.clone().into(), (elapsed_ms as i64).into(),
            state.into(), (Utc::now() + Duration::seconds(2)).to_rfc3339().into(), now.into(), dedup_key.to_string().into(),
        ],
    )
    .await
    .map(|_| ())
}

async fn outcome_fields(
    conn: &DatabaseConnection,
    dedup_key: &str,
    outcome: StoreOutcome,
) -> Result<
    (
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ),
    AppCommandError,
> {
    Ok(match outcome {
        StoreOutcome::Proposed {
            candidate_ids,
            experience_ids,
        } => (
            "proposed".into(),
            None,
            None,
            None,
            json_ids(candidate_ids)?,
            json_ids(experience_ids)?,
        ),
        StoreOutcome::Noop(reason) => ("noop".into(), None, None, Some(reason), None, None),
        StoreOutcome::Failed {
            kind,
            detail,
            retryable,
        } => {
            let attempts = query_one(
                conn,
                "SELECT attempts FROM memory_harvest_outbox WHERE dedup_key = ?",
                [dedup_key.to_string().into()],
            )
            .await?
            .and_then(|row| row.try_get::<i64>("", "attempts").ok())
            .unwrap_or(0);
            let state = if !retryable || attempts >= i64::from(USER_MEMORY_HARVEST_MAX_RETRIES) {
                "dead"
            } else {
                "failed"
            };
            (
                state.into(),
                Some(failure_kind_name(kind).into()),
                Some(detail),
                None,
                None,
                None,
            )
        }
    })
}

async fn insert_request<C: ConnectionTrait>(
    conn: &C,
    request: &MemoryHarvestRequest,
) -> Result<(), AppCommandError> {
    let now = Utc::now().to_rfc3339();
    execute(conn, "INSERT INTO memory_harvest_outbox (dedup_key, conversation_id, turn_nonce, agent_type, workspace_key, stop_reason, user_input_ref, assistant_input_ref, tool_outcome_ref, submitted_at, state, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'queued', ?)", [
        request.dedup_key().into(), request.conversation.clone().into(), (request.turn_nonce as i64).into(), agent_name(request.agent_type).into(), request.workspace_key.clone().into(), request.stop_reason.clone().into(), request.user_input_ref.clone().into(), request.assistant_input_ref.clone().into(), request.tool_outcome_ref.clone().into(), request.submitted_at.clone().into(), now.into(),
    ]).await.map(|_| ())
}

fn decode_request(row: QueryResult) -> Result<MemoryHarvestRequest, AppCommandError> {
    let agent: String = row.try_get("", "agent_type").map_err(database_error)?;
    Ok(MemoryHarvestRequest {
        conversation: row.try_get("", "conversation_id").map_err(database_error)?,
        turn_nonce: row
            .try_get::<i64>("", "turn_nonce")
            .map_err(database_error)?
            .max(0) as u64,
        agent_type: serde_json::from_value(serde_json::Value::String(agent))
            .map_err(|error| AppCommandError::configuration_invalid(error.to_string()))?,
        workspace_key: row.try_get("", "workspace_key").ok(),
        stop_reason: row.try_get("", "stop_reason").ok(),
        user_input_ref: row.try_get("", "user_input_ref").ok(),
        assistant_input_ref: row.try_get("", "assistant_input_ref").ok(),
        tool_outcome_ref: row.try_get("", "tool_outcome_ref").ok(),
        submitted_at: row.try_get("", "submitted_at").map_err(database_error)?,
    })
}

async fn find_state<C: ConnectionTrait>(
    conn: &C,
    key: &str,
) -> Result<Option<String>, AppCommandError> {
    Ok(query_one(
        conn,
        "SELECT state FROM memory_harvest_outbox WHERE dedup_key = ?",
        [key.to_string().into()],
    )
    .await?
    .and_then(|row| row.try_get("", "state").ok()))
}
async fn pending_count<C: ConnectionTrait>(conn: &C, scope: &str) -> Result<u32, AppCommandError> {
    Ok(query_one(conn, owned_harvest!("SELECT COUNT(*) AS count FROM memory_harvest_outbox WHERE state NOT IN ('proposed','noop','dead') AND",""), [scope.into()]).await?.and_then(|row| row.try_get::<i64>("", "count").ok()).unwrap_or(0).max(0) as u32)
}
fn failure_kind_name(kind: UserMemoryHarvestFailureKind) -> &'static str {
    match kind {
        UserMemoryHarvestFailureKind::Io => "io",
        UserMemoryHarvestFailureKind::InvalidInput => "invalid_input",
        UserMemoryHarvestFailureKind::SensitiveContent => "sensitive_content",
        UserMemoryHarvestFailureKind::Internal => "internal",
    }
}
fn json_ids(ids: Vec<String>) -> Result<Option<String>, AppCommandError> {
    if ids.is_empty() {
        Ok(None)
    } else {
        serde_json::to_string(&ids)
            .map(Some)
            .map_err(|error| AppCommandError::configuration_invalid(error.to_string()))
    }
}
