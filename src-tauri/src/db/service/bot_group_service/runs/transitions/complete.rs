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
use super::handoffs::{handoff_limit_reached, insert_handoff_step};
use super::state::{refresh_run_state, update_run_failure};

struct StepContext {
    step: run_step::Model,
    topic: topic::Model,
    group: group::Model,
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
        return completed_result(conn, txn, run_id, step_id, context.step.bot_id).await;
    }
    if !is_active_step(&context.step.status) {
        return Err(DbError::Validation("Bot run step is not active".into()));
    }
    super::super::super::access::require_workspace(
        &txn,
        (context.step.conversation_id, context.step.bot_id),
    )
    .await?;
    let targets = if context.group.conversation_id.is_some() {
        super::super::super::groups::conversation::touch_parent(&txn, &context.group).await?;
        Vec::new()
    } else if output.contains('@') && super::super::scheduled::is_scheduled(&txn, run_id).await? {
        // 指定 Bot 的定时任务只投递给该成员，回复中引用其他人不触发接力。
        Vec::new()
    } else {
        super::super::super::audience::for_reply(&txn, &context.group, &output).await?
    };
    let targets = super::handoffs::unaddressed_targets(&txn, run_id, targets).await?;
    let step_count = count_run_steps(&txn, run_id).await?;
    let limit_reached = handoff_limit_reached(&context.step, step_count, &targets);
    let now = Utc::now();
    let (output_message, bot_name) = write_completion(
        &txn,
        run_id,
        step_id,
        &context,
        output,
        targets,
        limit_reached,
        now,
    )
    .await?;
    refresh_run_state(&txn, run_id).await?;
    if limit_reached {
        update_run_failure(&txn, run_id, "Bot handoff limit reached").await?;
    }
    txn.commit().await?;
    Ok((
        get_run(conn, run_id).await?,
        message_info(output_message, Some(bot_name)),
    ))
}

async fn completed_result(
    conn: &DatabaseConnection,
    txn: sea_orm::DatabaseTransaction,
    run_id: i32,
    step_id: i32,
    bot_id: i32,
) -> Result<(BotGroupRunInfo, BotGroupMessageInfo), DbError> {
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
    Ok(StepContext { step, topic, group })
}

async fn count_run_steps<C: ConnectionTrait>(conn: &C, run_id: i32) -> Result<usize, DbError> {
    Ok(run_step::Entity::find()
        .filter(run_step::Column::RunId.eq(run_id))
        .count(conn)
        .await? as usize)
}

async fn write_completion<C: ConnectionTrait>(
    conn: &C,
    run_id: i32,
    step_id: i32,
    context: &StepContext,
    output: String,
    targets: Vec<i32>,
    limit_reached: bool,
    now: chrono::DateTime<Utc>,
) -> Result<(message::Model, String), DbError> {
    let bot = profile::Entity::find_by_id(context.step.bot_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot profile {}", context.step.bot_id)))?;
    update_step_as_finished(conn, &context.step, step_id, limit_reached, now).await?;
    let output = insert_output(
        conn,
        run_id,
        step_id,
        context.topic.id,
        context.step.bot_id,
        output,
        now,
    )
    .await?;
    if !limit_reached {
        create_handoffs(conn, run_id, step_id, context, targets, now).await?;
    }
    update_topic_activity(conn, context.topic.clone(), now).await?;
    Ok((output, bot.name))
}

async fn update_step_as_finished<C: ConnectionTrait>(
    conn: &C,
    step: &run_step::Model,
    step_id: i32,
    limit_reached: bool,
    now: chrono::DateTime<Utc>,
) -> Result<(), DbError> {
    let mut active = step.clone().into_active_model();
    active.status = Set(if limit_reached { "failed" } else { "completed" }.into());
    active.error = Set(limit_reached.then(|| "Bot handoff limit reached".into()));
    active.updated_at = Set(now);
    active.completed_at = Set(Some(now));
    active.id = Set(step_id);
    active.update(conn).await?;
    Ok(())
}

async fn insert_output<C: ConnectionTrait>(
    conn: &C,
    run_id: i32,
    step_id: i32,
    topic_id: i32,
    bot_id: i32,
    content: String,
    now: chrono::DateTime<Utc>,
) -> Result<message::Model, DbError> {
    Ok(message::ActiveModel {
        id: NotSet,
        topic_id: Set(topic_id),
        run_id: Set(Some(run_id)),
        run_step_id: Set(Some(step_id)),
        client_message_id: Set(None),
        sender_kind: Set("bot".into()),
        bot_id: Set(Some(bot_id)),
        content: Set(content),
        created_at: Set(now),
    }
    .insert(conn)
    .await?)
}

async fn create_handoffs<C: ConnectionTrait>(
    conn: &C,
    run_id: i32,
    step_id: i32,
    context: &StepContext,
    targets: Vec<i32>,
    now: chrono::DateTime<Utc>,
) -> Result<(), DbError> {
    for bot_id in targets {
        let conversation_id =
            ensure_member_session(conn, &context.group, &context.topic, bot_id).await?;
        insert_handoff_step(
            conn,
            run_id,
            bot_id,
            conversation_id,
            step_id,
            context.step.handoff_depth + 1,
            now,
        )
        .await?;
    }
    Ok(())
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
