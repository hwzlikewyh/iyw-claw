use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ActiveValue::NotSet, ColumnTrait, ConnectionTrait, DatabaseConnection,
    EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, Set,
};

use crate::db::entities::bot_group::{group, message, profile, run, run_step, topic};
use crate::db::error::DbError;

use super::super::super::profiles::profile_info;
use super::super::super::topics::message_info;
use super::super::super::{BotGroupMessageInfo, BotGroupRunInfo};
use super::super::member_session::ensure_member_session;
use super::super::read::get_run;
use super::super::RoundPlan;
use super::handoffs::{handoff_limit_reached, insert_handoff_step};
use super::state::{refresh_run_state, update_run_failure};

struct StepContext {
    step: run_step::Model,
    topic: topic::Model,
    group: group::Model,
    plan: Option<RoundPlan>,
}

pub async fn complete_step(
    conn: &DatabaseConnection,
    (run_id, step_id): (i32, i32),
    output: String,
) -> Result<(BotGroupRunInfo, BotGroupMessageInfo), DbError> {
    let output = output.trim().to_owned();
    if output.is_empty() {
        return Err(DbError::Validation(
            "Bot completed without a text response".into(),
        ));
    }
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let context = load_step_context(&txn, run_id, step_id).await?;
    if context.step.status == "completed" {
        return completed_result(conn, txn, &context.step).await;
    }
    if !is_active_step(&context.step.status) {
        return Err(DbError::Validation("Bot run step is not active".into()));
    }
    super::super::super::access::require_workspace(
        &txn,
        (context.step.conversation_id, context.step.bot_id),
    )
    .await?;
    let (targets, notice) = reply_targets(&txn, &context, &output).await?;
    let (output_message, bot_name) =
        write_completion(&txn, &context, (output, targets, notice)).await?;
    refresh_run_state(&txn, run_id).await?;
    if let Some(notice) = notice {
        update_run_failure(&txn, run_id, notice).await?;
    }
    tracing::info!(
        run_id,
        step_id,
        ?notice,
        "[bot-groups] Reply and handoffs recorded"
    );
    txn.commit().await?;
    Ok((
        get_run(conn, run_id).await?,
        message_info(output_message, Some(bot_name)),
    ))
}

async fn reply_targets(
    conn: &impl ConnectionTrait,
    context: &StepContext,
    output: &str,
) -> Result<(Vec<i32>, Option<&'static str>), DbError> {
    use super::super::super::{audience, groups};
    let step = &context.step;
    if context.group.conversation_id.is_some() {
        groups::conversation::touch_parent(conn, &context.group).await?;
        return Ok((vec![], None));
    }
    if super::super::scheduled::is_scheduled(conn, step.run_id).await? {
        return Ok((vec![], None));
    }
    if let Some(plan) = &context.plan {
        return plan.next(conn, (&context.group, step, output)).await;
    }
    let targets = audience::for_reply(conn, &context.group, output).await?;
    let targets = super::handoffs::next_targets(conn, step, targets).await?;
    if !targets.is_empty()
        && handoff_limit_reached(step, count_run_steps(conn, step.run_id).await?, &targets)
    {
        return Ok((vec![], Some(super::handoffs::HANDOFF_LIMIT_REASON)));
    }
    Ok((targets, None))
}

async fn completed_result(
    conn: &DatabaseConnection,
    txn: sea_orm::DatabaseTransaction,
    step: &run_step::Model,
) -> Result<(BotGroupRunInfo, BotGroupMessageInfo), DbError> {
    let (run_id, step_id, bot_id) = (step.run_id, step.id, step.bot_id);
    let output = message::Entity::find()
        .filter(message::Column::RunStepId.eq(step_id))
        .one(&txn)
        .await?
        .ok_or_else(|| DbError::Validation("Completed Bot step has no output".into()))?;
    let name = profile::Entity::find_by_id(bot_id)
        .one(&txn)
        .await?
        .map(profile_info)
        .transpose()?
        .map(|bot| bot.name);
    txn.commit().await?;
    Ok((get_run(conn, run_id).await?, message_info(output, name)))
}

async fn load_step_context<C: ConnectionTrait>(
    conn: &C,
    run_id: i32,
    step_id: i32,
) -> Result<StepContext, DbError> {
    let step = run_step::Entity::find_by_id(step_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot run step {step_id}")))?;
    if step.run_id != run_id {
        return Err(DbError::Validation(
            "Bot run step belongs to another run".into(),
        ));
    }
    let run = run::Entity::find_by_id(run_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot group run {run_id}")))?;
    let topic = topic::Entity::find_by_id(run.topic_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot group topic {}", run.topic_id)))?;
    let group = group::Entity::find_by_id(topic.group_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot group {}", topic.group_id)))?;
    let plan = RoundPlan::load(run.round_plan.as_deref())?;
    Ok(StepContext {
        step,
        topic,
        group,
        plan,
    })
}

async fn count_run_steps<C: ConnectionTrait>(conn: &C, run_id: i32) -> Result<usize, DbError> {
    Ok(run_step::Entity::find()
        .filter(run_step::Column::RunId.eq(run_id))
        .count(conn)
        .await? as usize)
}

async fn write_completion<C: ConnectionTrait>(
    conn: &C,
    context: &StepContext,
    (content, targets, notice): (String, Vec<i32>, Option<&str>),
) -> Result<(message::Model, String), DbError> {
    let step = &context.step;
    let bot = profile::Entity::find_by_id(step.bot_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot profile {}", step.bot_id)))?;
    let now = Utc::now();
    let mut active = step.clone().into_active_model();
    active.status = Set("completed".into());
    active.error = Set(notice.map(str::to_owned));
    active.updated_at = Set(now);
    active.completed_at = Set(Some(now));
    active.update(conn).await?;
    let output = message::ActiveModel {
        id: NotSet,
        topic_id: Set(context.topic.id),
        run_id: Set(Some(step.run_id)),
        run_step_id: Set(Some(step.id)),
        client_message_id: Set(None),
        sender_kind: Set("bot".into()),
        bot_id: Set(Some(step.bot_id)),
        content: Set(content),
        created_at: Set(now),
    }
    .insert(conn)
    .await?;
    for bot_id in targets {
        let conversation_id =
            ensure_member_session(conn, &context.group, &context.topic, bot_id).await?;
        insert_handoff_step(conn, step, (bot_id, conversation_id, now)).await?;
    }
    update_topic_activity(conn, context.topic.clone(), now).await?;
    Ok((output, bot.name))
}

async fn update_topic_activity<C: ConnectionTrait>(
    conn: &C,
    topic: topic::Model,
    now: chrono::DateTime<Utc>,
) -> Result<(), DbError> {
    let mut active = topic.into_active_model();
    active.updated_at = Set(now);
    active.update(conn).await?;
    Ok(())
}

fn is_active_step(status: &str) -> bool {
    matches!(status, "starting" | "running" | "waiting")
}
