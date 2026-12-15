use super::{commands, group, reason, Action, AppDatabase};
use commands::{BotGroupRunInfo, BotGroupRunStartInput};
use serde_json::{json, Value};

const MAX_REQUEST_ID_BYTES: usize = 96;

pub(super) async fn dispatch(db: &AppDatabase, action: Action) -> Result<Value, String> {
    let (group_id, topic_id, request_id, content, rounds, replay_from) = match action {
        Action::Start {
            group_id,
            topic_id,
            content,
            request_id,
            rounds,
        } => (group_id, topic_id, request_id, content, rounds, None),
        Action::Replay {
            group_id,
            topic_id,
            content,
            request_id,
            root_message_id,
        } => (
            group_id,
            topic_id,
            request_id,
            content.unwrap_or_default(),
            None,
            Some(root_message_id),
        ),
        Action::Status { group_id, topic_id } => return runs(db, (group_id, topic_id), None).await,
        Action::Stop {
            group_id,
            topic_id,
            run_id,
        } => return runs(db, (group_id, topic_id), Some(run_id)).await,
        _ => return Err("Unsupported discussion action".into()),
    };
    topic(db, group_id, topic_id).await?;
    let request = BotGroupRunStartInput {
        rounds,
        replay_from,
        topic_id,
        content,
        conversation_id: None,
        preferences: vec![],
        attachments: vec![],
        client_message_id: request_key(topic_id, &request_id)?,
    };
    let run = commands::bot_group_start_run_core(db, request)
        .await
        .map_err(reason)?;
    Ok(view(&run))
}

fn view(run: &BotGroupRunInfo) -> Value {
    let notice = match run.failure.as_deref() {
        Some("Bot handoff limit reached") => Some("handoff_limit"),
        Some("BOT_ROUNDS_ROSTER_CHANGED") => Some("roster_changed"),
        _ => None,
    };
    json!({"runId":run.id,"state":run.state,"topicId":run.topic_id,
        "rootMessageId":run.root_message_id,"rounds":run.rounds,"membersPerRound":run.members_per_round,
        "completedReplies":run.steps.iter().filter(|s|s.status=="completed").count(),
        "notice":notice})
}

fn request_key(topic_id: i32, id: &str) -> Result<String, String> {
    if id.is_empty()
        || id.len() > MAX_REQUEST_ID_BYTES
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
    {
        return Err("Invalid requestId".into());
    }
    Ok(format!("gateway-{topic_id}-{id}"))
}

async fn topic(db: &AppDatabase, group_id: i32, topic_id: i32) -> Result<(), String> {
    if !group(db, group_id)
        .await?
        .topics
        .iter()
        .any(|topic| topic.id == topic_id)
    {
        return Err("Topic does not belong to this group".into());
    }
    Ok(())
}

async fn runs(
    db: &AppDatabase,
    (group_id, topic_id): (i32, i32),
    stop: Option<i32>,
) -> Result<Value, String> {
    topic(db, group_id, topic_id).await?;
    if let Some(id) = stop {
        let active = commands::bot_group_get_active_runs_core(db, topic_id)
            .await
            .map_err(reason)?;
        if !active.iter().any(|run| run.id == id) {
            return Err("No such active run in this topic".into());
        }
        commands::bot_group_stop_run_core(db, id)
            .await
            .map_err(reason)?;
    }
    let history = commands::bot_group_get_run_history_core(db, topic_id)
        .await
        .map_err(reason)?;
    let runs: Vec<_> = history.iter().map(view).collect();
    Ok(json!({"groupId": group_id, "topicId": topic_id, "runs": runs}))
}

pub(super) async fn create_topic(
    db: &AppDatabase,
    group_id: i32,
    title: String,
) -> Result<Value, String> {
    group(db, group_id).await?;
    let topic =
        commands::create_bot_group_topic_core(db, commands::BotGroupTopicInput { group_id, title })
            .await
            .map_err(reason)?;
    Ok(json!({"groupId":group_id,"topicId":topic.id,"title":topic.title}))
}

// 会话由宿主令牌映射，不允许模型传入另一会话的 ID。
pub(super) async fn conversation(
    db: &AppDatabase,
    conversation: Option<i32>,
    change: Option<(i32, bool)>,
) -> Result<Value, String> {
    let conversation_id = conversation.ok_or("No active conversation")?;
    let current = commands::get_conversation_bot_group_core(db, conversation_id)
        .await
        .map_err(reason)?;
    let room = match change {
        None => current,
        Some((bot_id, true)) => {
            let input = commands::ConversationBotInput {
                conversation_id,
                bot_id,
            };
            Some(
                commands::add_conversation_bot_core(db, input)
                    .await
                    .map_err(reason)?,
            )
        }
        Some((bot_id, false)) => {
            let group_id = current.ok_or("No Bots in this conversation")?.id;
            let input = commands::BotGroupMemberInput { group_id, bot_id };
            Some(
                commands::remove_bot_group_member_core(db, input)
                    .await
                    .map_err(reason)?,
            )
        }
    };
    let members: Vec<_> = room
        .iter()
        .flat_map(|group| group.members.iter())
        .map(|m| json!({"botId":m.bot.id,"name":m.bot.name,"enabled":m.bot.enabled}))
        .collect();
    Ok(json!({"members":members}))
}
