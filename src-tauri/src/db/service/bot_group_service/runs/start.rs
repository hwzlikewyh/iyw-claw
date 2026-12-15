use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ActiveValue::NotSet, ColumnTrait, ConnectionTrait, DatabaseConnection,
    EntityTrait, IntoActiveModel, QueryFilter, Set,
};

use crate::db::entities::bot_group::{group, message, run, run_request, run_step, topic};
use crate::db::error::DbError;

use super::super::topics::message_info;
use super::super::{BotGroupMessageInfo, BotGroupRunInfo};
use super::member_session::ensure_member_session;

mod prepare;
pub use prepare::StartRunInput;
use prepare::{prepare_dispatch, prepare_run, PreparedRun};

struct RunTopicContext {
    topic: topic::Model,
    group: group::Model,
}

pub async fn start_run(
    conn: &DatabaseConnection,
    input: StartRunInput,
) -> Result<(BotGroupRunInfo, BotGroupMessageInfo), DbError> {
    let mut input = prepare_run(input)?;
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let context = load_topic_context(&txn, &input).await?;
    let replay = input.replay_from.is_some();
    if replay {
        prepare_dispatch(&txn, &context, &mut input).await?;
    }
    if let Some(existing) = message::Entity::find()
        .filter(message::Column::ClientMessageId.eq(input.client_message_id.clone()))
        .one(&txn)
        .await?
    {
        txn.commit().await?;
        if existing.topic_id != input.topic_id || existing.content != input.content {
            return Err(DbError::Validation(
                "Bot group message id was already used with different content".into(),
            ));
        }
        return replay_existing(conn, existing).await;
    }
    ensure_topic_idle(&txn, context.topic.id).await?;
    if !replay {
        prepare_dispatch(&txn, &context, &mut input).await?;
    }
    let now = Utc::now();
    super::super::groups::conversation::touch_parent(&txn, &context.group).await?;
    let (created_run, user_message) = create_run_rows(&txn, &input, &context, now).await?;
    if let Some((task_run_id, _)) = input.scheduled_bot {
        super::scheduled::attach(&txn, task_run_id, created_run.id).await?;
    }
    run_request::ActiveModel {
        run_id: Set(created_run.id),
        request_json: Set(input.request_json),
    }
    .insert(&txn)
    .await?;
    txn.commit().await?;
    let result_run = super::read::get_run(conn, created_run.id).await?;
    Ok((result_run, message_info(user_message, None)))
}

async fn load_topic_context<C: ConnectionTrait>(
    conn: &C,
    input: &PreparedRun,
) -> Result<RunTopicContext, DbError> {
    let topic = topic::Entity::find_by_id(input.topic_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot group topic {}", input.topic_id)))?;
    let group = group::Entity::find_by_id(topic.group_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot group {}", topic.group_id)))?;
    if group.conversation_id != input.conversation_id {
        return Err(DbError::Validation(
            "Bot topic does not belong to this conversation".into(),
        ));
    }
    super::super::groups::conversation::validate_binding(conn, &group).await?;
    Ok(RunTopicContext { topic, group })
}

async fn ensure_topic_idle<C: ConnectionTrait>(conn: &C, topic_id: i32) -> Result<(), DbError> {
    let active = run::Entity::find()
        .filter(run::Column::TopicId.eq(topic_id))
        .filter(run::Column::State.is_in(["running", "waiting"]))
        .one(conn)
        .await?;
    if active.is_some() {
        return Err(DbError::Validation(
            "This topic already has an active Bot run".into(),
        ));
    }
    Ok(())
}

async fn create_run_rows<C: ConnectionTrait>(
    conn: &C,
    input: &PreparedRun,
    context: &RunTopicContext,
    now: chrono::DateTime<Utc>,
) -> Result<(run::Model, message::Model), DbError> {
    let user_message = insert_user_message(conn, input, context.topic.id, now).await?;
    let round_plan = input
        .round_plan
        .as_ref()
        .map(super::RoundPlan::save)
        .transpose()?;
    let created_run =
        insert_run(conn, (context.topic.id, user_message.id), (round_plan, now)).await?;
    let user_message = attach_message_to_run(conn, user_message, created_run.id).await?;
    create_initial_steps(conn, input, context, &created_run, now).await?;
    update_topic_activity(conn, context.topic.clone(), now).await?;
    Ok((created_run, user_message))
}

async fn insert_user_message<C: ConnectionTrait>(
    conn: &C,
    input: &PreparedRun,
    topic_id: i32,
    now: chrono::DateTime<Utc>,
) -> Result<message::Model, DbError> {
    Ok(message::ActiveModel {
        id: NotSet,
        topic_id: Set(topic_id),
        run_id: Set(None),
        run_step_id: Set(None),
        client_message_id: Set(Some(input.client_message_id.clone())),
        sender_kind: Set("user".into()),
        bot_id: Set(None),
        content: Set(input.content.clone()),
        created_at: Set(now),
    }
    .insert(conn)
    .await?)
}

async fn insert_run<C: ConnectionTrait>(
    conn: &C,
    (topic_id, root_message_id): (i32, i32),
    (round_plan, now): (Option<String>, chrono::DateTime<Utc>),
) -> Result<run::Model, DbError> {
    Ok(run::ActiveModel {
        id: NotSet,
        topic_id: Set(topic_id),
        root_message_id: Set(root_message_id),
        round_plan: Set(round_plan),
        state: Set("running".into()),
        created_at: Set(now),
        updated_at: Set(now),
        completed_at: Set(None),
        failure: Set(None),
    }
    .insert(conn)
    .await?)
}

async fn attach_message_to_run<C: ConnectionTrait>(
    conn: &C,
    message: message::Model,
    run_id: i32,
) -> Result<message::Model, DbError> {
    let mut message_active = message.into_active_model();
    message_active.run_id = Set(Some(run_id));
    Ok(message_active.update(conn).await?)
}

async fn create_initial_steps<C: ConnectionTrait>(
    conn: &C,
    input: &PreparedRun,
    context: &RunTopicContext,
    run: &run::Model,
    now: chrono::DateTime<Utc>,
) -> Result<(), DbError> {
    for bot_id in &input.bot_ids {
        let conversation_id =
            ensure_member_session(conn, &context.group, &context.topic, *bot_id).await?;
        insert_step(conn, run.id, *bot_id, conversation_id, now).await?;
    }
    Ok(())
}

async fn update_topic_activity<C: ConnectionTrait>(
    conn: &C,
    topic: topic::Model,
    now: chrono::DateTime<Utc>,
) -> Result<(), DbError> {
    let mut topic_active = topic.into_active_model();
    topic_active.updated_at = Set(now);
    topic_active.update(conn).await?;
    Ok(())
}

async fn replay_existing(
    conn: &DatabaseConnection,
    existing: message::Model,
) -> Result<(BotGroupRunInfo, BotGroupMessageInfo), DbError> {
    let run_id = run::Entity::find()
        .filter(run::Column::RootMessageId.eq(existing.id))
        .one(conn)
        .await?
        .map(|row| row.id)
        .ok_or_else(|| DbError::Validation("Duplicate message has no Bot group run".into()))?;
    Ok((
        super::read::get_run(conn, run_id).await?,
        message_info(existing, None),
    ))
}

async fn insert_step<C: ConnectionTrait>(
    conn: &C,
    run_id: i32,
    bot_id: i32,
    conversation_id: i32,
    now: chrono::DateTime<Utc>,
) -> Result<run_step::Model, DbError> {
    Ok(run_step::ActiveModel {
        id: NotSet,
        run_id: Set(run_id),
        bot_id: Set(bot_id),
        conversation_id: Set(conversation_id),
        parent_step_id: Set(None),
        handoff_depth: Set(0),
        status: Set("queued".into()),
        baseline_turn_count: Set(0),
        connection_id: Set(None),
        claimed_at: Set(None),
        error: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
        completed_at: Set(None),
    }
    .insert(conn)
    .await?)
}
