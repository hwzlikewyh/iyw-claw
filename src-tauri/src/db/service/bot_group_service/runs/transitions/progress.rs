use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, DbBackend, EntityTrait,
    IntoActiveModel, QueryFilter, Set, Statement,
};

use crate::db::entities::bot_group::run_step;
use crate::db::error::DbError;

use super::super::super::access::require_workspace;
use super::super::member_workspace;
use super::super::read::get_run;
use super::state::refresh_run_state;
use crate::db::service::bot_group_service::BotGroupRunInfo;

pub async fn claim_step(
    conn: &DatabaseConnection,
    run_id: i32,
    step_id: i32,
) -> Result<bool, DbError> {
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let Some(step) = run_step::Entity::find_by_id(step_id)
        .filter(run_step::Column::RunId.eq(run_id))
        .filter(run_step::Column::Status.is_in(["queued", "starting"]))
        .filter(run_step::Column::ConnectionId.is_null())
        .one(&txn)
        .await?
    else {
        return Ok(false);
    };
    let access = require_workspace(&txn, (step.conversation_id, step.bot_id)).await?;
    if workspace_busy(&txn, access.workspace.id, step_id).await? {
        return Ok(false);
    }
    let now = Utc::now();
    let result = run_step::Entity::update_many()
        .col_expr(
            run_step::Column::Status,
            sea_orm::sea_query::Expr::value("starting"),
        )
        .col_expr(
            run_step::Column::ClaimedAt,
            sea_orm::sea_query::Expr::value(now),
        )
        .col_expr(
            run_step::Column::UpdatedAt,
            sea_orm::sea_query::Expr::value(now),
        )
        .filter(run_step::Column::Id.eq(step_id))
        .filter(run_step::Column::RunId.eq(run_id))
        .filter(run_step::Column::Status.eq(step.status))
        .exec(&txn)
        .await?;
    txn.commit().await?;
    if result.rows_affected == 0 {
        return Ok(false);
    }
    if let Err(error) = member_workspace::prepare(&access).await {
        tracing::warn!(run_id, step_id, %error, "[bot-groups] Workspace preparation failed");
        super::state::fail_step(conn, run_id, step_id, error.to_string()).await?;
        return Err(error);
    }
    Ok(run_step::Entity::find_by_id(step_id)
        .filter(run_step::Column::Status.eq("starting"))
        .one(conn)
        .await?
        .is_some())
}

// 不同话题共享同一成员的文件夹，需要串行写入。其他成员可并行执行。
async fn workspace_busy(
    conn: &impl ConnectionTrait,
    folder_id: i32,
    step_id: i32,
) -> Result<bool, DbError> {
    let query = Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "SELECT 1 FROM bot_group_run_step s JOIN conversation c ON c.id = s.conversation_id
         WHERE c.folder_id = ? AND s.id != ? AND s.status IN ('starting','running','waiting') LIMIT 1",
        [folder_id.into(), step_id.into()],
    );
    Ok(conn.query_one_raw(query).await?.is_some())
}

pub async fn record_step_progress(
    conn: &DatabaseConnection,
    step_id: i32,
    baseline_turn_count: i32,
    connection_id: String,
) -> Result<(), DbError> {
    let connection_id = connection_id.trim().to_string();
    if baseline_turn_count < 0 || connection_id.is_empty() || connection_id.len() > 160 {
        return Err(DbError::Validation("Invalid Bot run progress data".into()));
    }
    let result = run_step::Entity::update_many()
        .col_expr(
            run_step::Column::BaselineTurnCount,
            sea_orm::sea_query::Expr::value(baseline_turn_count),
        )
        .col_expr(
            run_step::Column::ConnectionId,
            sea_orm::sea_query::Expr::value(Some(connection_id)),
        )
        .col_expr(
            run_step::Column::UpdatedAt,
            sea_orm::sea_query::Expr::value(Utc::now()),
        )
        .filter(run_step::Column::Id.eq(step_id))
        .filter(run_step::Column::Status.eq("starting"))
        .filter(run_step::Column::ConnectionId.is_null())
        .exec(conn)
        .await?;
    if result.rows_affected == 0 {
        return Err(DbError::Validation("Bot run step is not active".into()));
    }
    Ok(())
}

pub async fn mark_step_waiting(
    conn: &DatabaseConnection,
    identity: (i32, i32),
) -> Result<BotGroupRunInfo, DbError> {
    set_step_status(conn, identity, "waiting").await
}

pub async fn mark_step_running(
    conn: &DatabaseConnection,
    identity: (i32, i32),
) -> Result<BotGroupRunInfo, DbError> {
    set_step_status(conn, identity, "running").await
}

pub async fn resume_step(
    conn: &DatabaseConnection,
    identity: (i32, i32),
) -> Result<BotGroupRunInfo, DbError> {
    set_step_status(conn, identity, "running").await
}

async fn set_step_status(
    conn: &DatabaseConnection,
    (run_id, step_id): (i32, i32),
    status: &str,
) -> Result<BotGroupRunInfo, DbError> {
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let row = run_step::Entity::find_by_id(step_id)
        .filter(run_step::Column::RunId.eq(run_id))
        .one(&txn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot run step {step_id}")))?;
    if !matches!(row.status.as_str(), "starting" | "running" | "waiting") {
        return Err(DbError::Validation("Bot run step is not active".into()));
    }
    require_workspace(&txn, (row.conversation_id, row.bot_id)).await?;
    let mut active = row.into_active_model();
    active.status = Set(status.into());
    active.updated_at = Set(Utc::now());
    active.update(&txn).await?;
    refresh_run_state(&txn, run_id).await?;
    txn.commit().await?;
    get_run(conn, run_id).await
}
