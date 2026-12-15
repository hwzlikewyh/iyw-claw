use crate::commands::bot_groups::{
    self as commands, BotDeleteInput, BotDeleteTarget, BotGroupMemberInput, BotGroupReplyMode,
    BotGroupUpdateInput, BotProfileUpdateInput,
};
use crate::db::service::bot_group_service as groups;
use crate::db::AppDatabase;
use serde::Deserialize;
use serde_json::{json, Value};

const STYLE_HEADER: &str = "[Bot preferences]\n";
mod discussion;

#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Action {
    ConversationMembers,
    JoinConversation {
        bot_id: i32,
    },
    LeaveConversation {
        bot_id: i32,
    },
    UpdateBot {
        bot_id: i32,
        patch: ProfilePatch,
    },
    UpdateGroup {
        group_id: i32,
        patch: GroupPatch,
    },
    CreateTopic {
        group_id: i32,
        title: String,
    },
    AddMember {
        group_id: i32,
        bot_id: i32,
    },
    RemoveMember {
        group_id: i32,
        bot_id: i32,
    },
    Delete {
        target: BotDeleteTarget,
        expected_name: String,
    },
    Start {
        group_id: i32,
        topic_id: i32,
        content: String,
        request_id: String,
        rounds: Option<usize>,
    },
    Replay {
        group_id: i32,
        topic_id: i32,
        root_message_id: i32,
        request_id: String,
        content: Option<String>,
    },
    Status {
        group_id: i32,
        topic_id: i32,
    },
    Stop {
        group_id: i32,
        topic_id: i32,
        run_id: i32,
    },
}

#[derive(Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProfilePatch {
    name: Option<String>,
    description: Option<String>,
    persona: Option<String>,
    preferences: Option<String>,
    model_id: Option<String>,
    avatar: Option<i32>,
    enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GroupPatch {
    name: Option<String>,
    reply_mode: Option<BotGroupReplyMode>,
    selected_bot_id: Option<i32>,
}

pub(super) async fn manage(
    db: &AppDatabase,
    input: Value,
    current: Option<i32>,
) -> Result<Value, String> {
    match super::parse::<Action>(input)? {
        Action::ConversationMembers => discussion::conversation(db, current, None).await,
        Action::JoinConversation { bot_id } => {
            discussion::conversation(db, current, Some((bot_id, true))).await
        }
        Action::LeaveConversation { bot_id } => {
            discussion::conversation(db, current, Some((bot_id, false))).await
        }
        Action::UpdateBot { bot_id, patch } => update_bot(db, bot_id, patch).await,
        Action::UpdateGroup { group_id, patch } => update_group(db, group_id, patch).await,
        Action::AddMember { group_id, bot_id } => {
            member(db, BotGroupMemberInput { group_id, bot_id }, true).await
        }
        Action::RemoveMember { group_id, bot_id } => {
            member(db, BotGroupMemberInput { group_id, bot_id }, false).await
        }
        Action::CreateTopic { group_id, title } => {
            discussion::create_topic(db, group_id, title).await
        }
        Action::Delete {
            target,
            expected_name,
        } => delete(db, target, expected_name).await,
        action => discussion::dispatch(db, action).await,
    }
}

fn reason(error: crate::app_error::AppCommandError) -> String {
    match error.detail.as_deref() {
        Some(text) if text.contains("BOT_DELETE_BUSY") => "BOT_DELETE_BUSY".into(),
        Some(text) if text.contains("BOT_DELETE_RENAMED") => "BOT_DELETE_RENAMED".into(),
        Some(text) if text.starts_with("validation error: ") => text.to_string(),
        Some(text) if text.starts_with("not found: ") => "Bot target not found".into(),
        _ => error.message,
    }
}

async fn group(db: &AppDatabase, id: i32) -> Result<commands::BotGroupInfo, String> {
    let result = groups::get_group(&db.conn, id)
        .await
        .map_err(|error| reason(error.into()))?;
    if result.conversation_id.is_some() {
        return Err("Select an existing standalone Bot group".into());
    }
    Ok(result)
}

async fn member(db: &AppDatabase, input: BotGroupMemberInput, add: bool) -> Result<Value, String> {
    group(db, input.group_id).await?;
    let result = if add {
        commands::add_bot_group_member_core(db, input).await
    } else {
        commands::remove_bot_group_member_core(db, input).await
    }
    .map_err(reason)?;
    Ok(json!({"groupId":result.id,"botId":input.bot_id,"member":add}))
}

async fn update_group(db: &AppDatabase, id: i32, patch: GroupPatch) -> Result<Value, String> {
    if patch.name.is_none() && patch.reply_mode.is_none() && patch.selected_bot_id.is_none() {
        return Err("Empty group patch".into());
    }
    let current = group(db, id).await?;
    let reply_mode = patch.reply_mode.unwrap_or(current.reply_mode);
    if patch.selected_bot_id.is_some() && reply_mode != BotGroupReplyMode::Selected {
        return Err("selectedBotId requires selected reply mode".into());
    }
    let result = commands::update_bot_group_core(
        db,
        BotGroupUpdateInput {
            id,
            name: patch.name.unwrap_or(current.name),
            reply_mode,
            selected_bot_id: patch.selected_bot_id.or(current.selected_bot_id),
        },
    )
    .await
    .map_err(reason)?;
    Ok(
        json!({"groupId":result.id,"name":result.name,"replyMode":result.reply_mode,"selectedBotId":result.selected_bot_id}),
    )
}

async fn update_bot(db: &AppDatabase, id: i32, patch: ProfilePatch) -> Result<Value, String> {
    if patch == ProfilePatch::default() {
        return Err("Empty Bot patch".into());
    }
    let bot = commands::list_bot_profiles_core(db)
        .await
        .map_err(reason)?
        .into_iter()
        .find(|bot| bot.id == id)
        .ok_or("Bot not found")?;
    let saved = commands::update_bot_profile_core(
        db,
        BotProfileUpdateInput {
            id,
            name: patch.name.unwrap_or(bot.name),
            description: patch.description.unwrap_or(bot.description),
            agent_type: bot.agent_type,
            model_id: patch.model_id,
            avatar: patch.avatar,
            persona: merge_persona(&bot.persona, patch.persona, patch.preferences),
            enabled: patch.enabled.unwrap_or(bot.enabled),
            capabilities: None,
        },
    )
    .await
    .map_err(reason)?;
    Ok(
        json!({"id":saved.id,"name":saved.name,"avatar":saved.avatar,"modelId":saved.model_id,"enabled":saved.enabled}),
    )
}

fn merge_persona(current: &str, role: Option<String>, style: Option<String>) -> String {
    if role.is_none() && style.is_none() {
        return current.into();
    }
    let (old_role, old_style) = current
        .rsplit_once(STYLE_HEADER)
        .filter(|(prefix, _)| prefix.is_empty() || prefix.ends_with("\n\n"))
        .unwrap_or((current, ""));
    let role = role.as_deref().unwrap_or(old_role).trim_end();
    let style = style.as_deref().unwrap_or(old_style).trim();
    if style.is_empty() {
        return role.into();
    }
    format!("{role}\n\n{STYLE_HEADER}{style}")
}

async fn delete(
    db: &AppDatabase,
    target: BotDeleteTarget,
    expected_name: String,
) -> Result<Value, String> {
    let paused = commands::delete_bot_group_item_core(
        db,
        BotDeleteInput {
            target,
            expected_name,
        },
    )
    .await
    .map_err(reason)?;
    Ok(json!({"deleted":true,"target":target,"pausedTasks":paused}))
}
