use super::super::{replay, rounds, validate_content, RoundPlan};
use super::RunTopicContext;
use crate::db::entities::bot_group::group;
use crate::db::error::DbError;
use crate::db::service::bot_group_service::audience;
use sea_orm::ConnectionTrait;

pub struct StartRunInput {
    pub rounds: Option<usize>,
    pub scheduled_bot: Option<(i32, i32)>,
    pub replay_from: Option<i32>,
    pub conversation_id: Option<i32>,
    pub expected_recipients: Vec<i32>,
    pub request_json: String,
    pub topic_id: i32,
    pub content: String,
    pub client_message_id: String,
}

pub(super) struct PreparedRun {
    pub(super) rounds: Option<usize>,
    pub(super) scheduled_bot: Option<(i32, i32)>,
    pub(super) replay_from: Option<i32>,
    pub(super) conversation_id: Option<i32>,
    pub(super) expected_recipients: Vec<i32>,
    pub(super) request_json: String,
    pub(super) topic_id: i32,
    pub(super) content: String,
    pub(super) client_message_id: String,
    pub(super) bot_ids: Vec<i32>,
    pub(super) round_plan: Option<RoundPlan>,
}

pub(super) async fn prepare_dispatch(
    conn: &impl ConnectionTrait,
    context: &RunTopicContext,
    input: &mut PreparedRun,
) -> Result<(), DbError> {
    if let Some(source) = input.replay_from {
        if input.scheduled_bot.is_some() {
            return Err(DbError::Validation("Invalid scheduled replay".into()));
        }
        let mut replay = replay::load(conn, context.topic.id, source).await?;
        replay.check(conn, &context.group, &input.content).await?;
        input.content = replay.content;
        input.request_json = replay.request;
        input.bot_ids = replay.bots;
        input.round_plan = replay.plan;
        return Ok(());
    }
    prepare_audience(conn, &context.group, input).await
}

async fn prepare_audience(
    conn: &impl ConnectionTrait,
    group: &group::Model,
    input: &mut PreparedRun,
) -> Result<(), DbError> {
    input.bot_ids = if let Some((_, id)) = input.scheduled_bot {
        // ensure_member_session 在同一事务里校验成员关系与启用状态。
        vec![id]
    } else if let Some(plan) = rounds::for_user(conn, group, (&input.content, input.rounds)).await?
    {
        let first = plan.members[0];
        input.round_plan = Some(plan);
        vec![first]
    } else {
        audience::for_user(conn, group, &input.content).await?
    };
    validate_recipients(input)
}

pub(super) fn prepare_run(input: StartRunInput) -> Result<PreparedRun, DbError> {
    if input.rounds.is_some()
        && (input.conversation_id.is_some()
            || input.scheduled_bot.is_some()
            || input.replay_from.is_some())
    {
        return Err(DbError::Validation(
            "Rounds require a standalone group message".into(),
        ));
    }
    let content = if input.replay_from.is_some() && input.content.is_empty() {
        String::new()
    } else {
        validate_content(input.content)?
    };
    Ok(PreparedRun {
        rounds: input.rounds,
        scheduled_bot: input.scheduled_bot,
        replay_from: input.replay_from,
        conversation_id: input.conversation_id,
        expected_recipients: input.expected_recipients,
        request_json: input.request_json,
        topic_id: input.topic_id,
        content,
        client_message_id: validate_client_id(input.client_message_id)?,
        bot_ids: Vec::new(),
        round_plan: None,
    })
}

// 普通对话仅提交本轮收件人的设置。名单变化或解析结果不一致时整轮拒绝，避免误投。
fn validate_recipients(input: &PreparedRun) -> Result<(), DbError> {
    if input.conversation_id.is_none() {
        return Ok(());
    }
    let expected = &input.expected_recipients;
    if expected.len() != input.bot_ids.len()
        || input.bot_ids.iter().any(|id| !expected.contains(id))
    {
        return Err(DbError::Validation(
            "Bot 收件人已变化，请重新核对提及的成员".into(),
        ));
    }
    Ok(())
}

fn validate_client_id(value: String) -> Result<String, DbError> {
    let value = value.trim().to_string();
    if value.is_empty() || value.chars().count() > 160 {
        return Err(DbError::Validation("Invalid Bot group message id".into()));
    }
    Ok(value)
}
