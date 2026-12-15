use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait,
    IntoActiveModel, QueryFilter, QueryOrder, Set,
};

use crate::db::entities::bot_group::{run, run_step, topic};
use crate::db::error::DbError;
use crate::db::service::bot_group_service::BotGroupRunInfo;
use sea_orm::QuerySelect;

use super::super::read::get_run;

pub(in crate::db::service::bot_group_service) async fn stop_member_steps(
    conn: &impl ConnectionTrait,
    bot_id: i32,
    group_id: Option<i32>,
) -> Result<(), DbError> {
    let mut steps = run_step::Entity::find()
        .filter(run_step::Column::BotId.eq(bot_id))
        .filter(run_step::Column::Status.is_in(["queued", "starting", "running", "waiting"]));
    if let Some(group_id) = group_id {
        let topics = topic::Entity::find()
            .select_only()
            .column(topic::Column::Id)
            .filter(topic::Column::GroupId.eq(group_id))
            .into_tuple::<i32>()
            .all(conn)
            .await?;
        let runs = run::Entity::find()
            .select_only()
            .column(run::Column::Id)
            .filter(run::Column::TopicId.is_in(topics))
            .filter(run::Column::State.is_in(["running", "waiting"]))
            .into_tuple::<i32>()
            .all(conn)
            .await?;
        steps = steps.filter(run_step::Column::RunId.is_in(runs));
    }
    let now = Utc::now();
    for step in steps.all(conn).await? {
        let run_id = step.run_id;
        let mut active = step.into_active_model();
        active.status = Set("stopped".into());
        active.completed_at = Set(Some(now));
        active.updated_at = Set(now);
        active.update(conn).await?;
        refresh_run_state(conn, run_id).await?;
        tracing::info!(bot_id, run_id, "[bot-groups] Stopped revoked member step");
    }
    Ok(())
}

pub async fn fail_step(
    conn: &DatabaseConnection,
    run_id: i32,
    step_id: i32,
    error: String,
) -> Result<BotGroupRunInfo, DbError> {
    let error = error.trim().chars().take(500).collect::<String>();
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let row = run_step::Entity::find_by_id(step_id)
        .one(&txn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot run step {step_id}")))?;
    if row.run_id != run_id {
        return Err(DbError::Validation(
            "Bot run step belongs to another run".into(),
        ));
    }
    if matches!(row.status.as_str(), "completed" | "failed" | "stopped") {
        txn.commit().await?;
        return get_run(conn, run_id).await;
    }
    let now = Utc::now();
    let mut active = row.into_active_model();
    active.status = Set("failed".into());
    active.error = Set(Some(error.clone()));
    active.updated_at = Set(now);
    active.completed_at = Set(Some(now));
    active.update(&txn).await?;
    refresh_run_state(&txn, run_id).await?;
    update_run_failure(&txn, run_id, &error).await?;
    txn.commit().await?;
    get_run(conn, run_id).await
}

pub async fn stop_run(conn: &DatabaseConnection, run_id: i32) -> Result<Vec<String>, DbError> {
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let row = run::Entity::find_by_id(run_id)
        .one(&txn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot group run {run_id}")))?;
    if matches!(row.state.as_str(), "completed" | "stopped" | "failed") {
        txn.commit().await?;
        return Ok(Vec::new());
    }
    let active_steps = run_step::Entity::find()
        .filter(run_step::Column::RunId.eq(run_id))
        .filter(run_step::Column::Status.is_in(["starting", "running", "waiting"]))
        .all(&txn)
        .await?;
    let connections = active_steps
        .iter()
        .filter_map(|step| step.connection_id.clone())
        .collect();
    mark_run_steps_stopped(&txn, run_id, Utc::now()).await?;
    let mut active = row.into_active_model();
    active.state = Set("stopped".into());
    active.updated_at = Set(Utc::now());
    active.completed_at = Set(Some(Utc::now()));
    active.update(&txn).await?;
    txn.commit().await?;
    Ok(connections)
}

pub(super) async fn refresh_run_state<C: ConnectionTrait>(
    conn: &C,
    run_id: i32,
) -> Result<(), DbError> {
    let steps = run_step::Entity::find()
        .filter(run_step::Column::RunId.eq(run_id))
        .all(conn)
        .await?;
    let row = run::Entity::find_by_id(run_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot group run {run_id}")))?;
    let mut state = run_state(&steps);
    let interrupted = row.round_plan.is_some()
        && state == "completed"
        && steps.iter().any(|step| step.status == "stopped");
    let now = Utc::now();
    let mut active = row.into_active_model();
    if interrupted {
        state = "stopped";
        active.failure = Set(Some("BOT_ROUNDS_ROSTER_CHANGED".into()));
    }
    active.state = Set(state.into());
    active.updated_at = Set(now);
    if matches!(state, "completed" | "failed" | "stopped") {
        active.completed_at = Set(Some(now));
    }
    active.update(conn).await?;
    Ok(())
}

pub(super) async fn update_run_failure<C: ConnectionTrait>(
    conn: &C,
    run_id: i32,
    failure: &str,
) -> Result<(), DbError> {
    let row = run::Entity::find_by_id(run_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot group run {run_id}")))?;
    let mut active = row.into_active_model();
    active.failure = Set(Some(failure.chars().take(500).collect()));
    active.updated_at = Set(Utc::now());
    active.update(conn).await?;
    Ok(())
}

fn run_state(steps: &[run_step::Model]) -> &'static str {
    if steps
        .iter()
        .any(|step| matches!(step.status.as_str(), "queued" | "starting" | "running"))
    {
        "running"
    } else if steps.iter().any(|step| step.status == "waiting") {
        "waiting"
    } else if steps.iter().any(|step| step.status == "failed") {
        "failed"
    } else if steps.iter().all(|step| step.status == "stopped") {
        "stopped"
    } else {
        "completed"
    }
}

async fn mark_run_steps_stopped<C: ConnectionTrait>(
    conn: &C,
    run_id: i32,
    now: chrono::DateTime<Utc>,
) -> Result<(), DbError> {
    for step in run_step::Entity::find()
        .filter(run_step::Column::RunId.eq(run_id))
        .filter(run_step::Column::Status.is_in(["queued", "starting", "running", "waiting"]))
        .order_by_asc(run_step::Column::Id)
        .all(conn)
        .await?
    {
        let mut active = step.into_active_model();
        active.status = Set("stopped".into());
        active.updated_at = Set(now);
        active.completed_at = Set(Some(now));
        active.update(conn).await?;
    }
    Ok(())
}
