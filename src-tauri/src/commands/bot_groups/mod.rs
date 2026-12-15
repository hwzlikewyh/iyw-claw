mod delivery;
mod prompt;
mod request;
pub(crate) use request::MemberPreferences;
mod runtime;
pub(crate) use request::MAX_REQUEST_BYTES;

#[cfg(feature = "tauri-runtime")]
mod tauri_commands;

#[cfg(feature = "tauri-runtime")]
pub use tauri_commands::*;

use serde::Deserialize;

use crate::app_error::AppCommandError;
use crate::db::service::bot_group_service;
use crate::db::AppDatabase;
use crate::models::AgentType;

pub use bot_group_service::{
    BotCapabilityCeiling, BotDeleteTarget, BotGroupInfo, BotGroupMessageInfo, BotGroupReplyMode,
    BotGroupRunInfo, BotGroupTopicInfo, BotProfileInfo,
};
pub(crate) use runtime::start_targeted;
pub use runtime::{
    bot_group_get_active_runs_core, bot_group_get_run_history_core, bot_group_start_run_core,
    bot_group_stop_run_core, run_worker,
};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotProfileInput {
    pub name: String,
    pub description: String,
    pub agent_type: AgentType,
    pub model_id: Option<String>,
    pub avatar: Option<i32>,
    pub persona: String,
    #[serde(default = "BotCapabilityCeiling::full_access")]
    pub capabilities: BotCapabilityCeiling,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotProfileUpdateInput {
    pub id: i32,
    pub name: String,
    pub description: String,
    pub agent_type: AgentType,
    pub model_id: Option<String>,
    pub avatar: Option<i32>,
    pub persona: String,
    pub enabled: bool,
    pub capabilities: Option<BotCapabilityCeiling>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotGroupCreateInput {
    pub name: String,
    pub folder_id: Option<i32>,
    pub folder_path: Option<String>,
    pub bot_ids: Vec<i32>,
    pub reply_mode: BotGroupReplyMode,
    pub selected_bot_id: Option<i32>,
    pub first_topic_title: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotGroupUpdateInput {
    pub id: i32,
    pub name: String,
    pub reply_mode: BotGroupReplyMode,
    pub selected_bot_id: Option<i32>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotGroupMemberInput {
    pub group_id: i32,
    pub bot_id: i32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationBotInput {
    pub conversation_id: i32,
    pub bot_id: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotGroupTopicInput {
    pub group_id: i32,
    pub title: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotGroupRunStartInput {
    pub rounds: Option<usize>,
    pub replay_from: Option<i32>,
    #[serde(default)]
    pub conversation_id: Option<i32>,
    #[serde(default)]
    pub preferences: Vec<request::MemberPreferences>,
    #[serde(default)]
    pub attachments: Vec<crate::acp::types::PromptInputBlock>,
    pub topic_id: i32,
    pub content: String,
    pub client_message_id: String,
}

pub async fn list_bot_profiles_core(
    db: &AppDatabase,
) -> Result<Vec<BotProfileInfo>, AppCommandError> {
    bot_group_service::list_profiles(&db.conn)
        .await
        .map_err(AppCommandError::from)
}

pub async fn create_bot_profile_core(
    db: &AppDatabase,
    input: BotProfileInput,
) -> Result<BotProfileInfo, AppCommandError> {
    let profile = bot_group_service::create_profile(
        &db.conn,
        input.name,
        input.description,
        input.agent_type,
        input.persona,
        (input.model_id, input.avatar),
        input.capabilities,
    )
    .await
    .map_err(AppCommandError::from)?;
    tracing::info!(bot_id = profile.id, "[bot-groups] Bot profile created");
    runtime::catalog_changed();
    Ok(profile)
}

pub async fn update_bot_profile_core(
    db: &AppDatabase,
    input: BotProfileUpdateInput,
) -> Result<BotProfileInfo, AppCommandError> {
    bot_group_service::update_profile(
        &db.conn,
        input.id,
        input.name,
        input.description,
        input.agent_type,
        input.persona,
        (input.model_id, input.avatar),
        input.enabled,
        input.capabilities,
    )
    .await
    .inspect(|_| runtime::catalog_changed())
    .map_err(AppCommandError::from)
}

pub async fn list_bot_groups_core(db: &AppDatabase) -> Result<Vec<BotGroupInfo>, AppCommandError> {
    bot_group_service::list_groups(&db.conn)
        .await
        .map_err(AppCommandError::from)
}

pub async fn get_conversation_bot_group_core(
    db: &AppDatabase,
    conversation_id: i32,
) -> Result<Option<BotGroupInfo>, AppCommandError> {
    Ok(bot_group_service::get_conversation_bot_group(&db.conn, conversation_id).await?)
}

pub async fn add_conversation_bot_core(
    db: &AppDatabase,
    input: ConversationBotInput,
) -> Result<BotGroupInfo, AppCommandError> {
    let room =
        bot_group_service::add_conversation_bot(&db.conn, input.conversation_id, input.bot_id)
            .await?;
    runtime::catalog_changed();
    Ok(room)
}

pub async fn create_bot_group_core(
    db: &AppDatabase,
    input: BotGroupCreateInput,
) -> Result<BotGroupInfo, AppCommandError> {
    let group = bot_group_service::create_group(
        &db.conn,
        input.name,
        (input.folder_id, input.folder_path),
        input.bot_ids,
        input.reply_mode,
        input.selected_bot_id,
        input.first_topic_title,
    )
    .await
    .map_err(AppCommandError::from)?;
    tracing::info!(
        group_id = group.id,
        folder_id = group.folder_id,
        members = group.members.len(),
        "[bot-groups] Group created"
    );
    runtime::catalog_changed();
    Ok(group)
}

pub async fn update_bot_group_core(
    db: &AppDatabase,
    input: BotGroupUpdateInput,
) -> Result<BotGroupInfo, AppCommandError> {
    bot_group_service::update_group(
        &db.conn,
        input.id,
        input.name,
        input.reply_mode,
        input.selected_bot_id,
    )
    .await
    .inspect(|_| runtime::catalog_changed())
    .map_err(AppCommandError::from)
}

pub async fn add_bot_group_member_core(
    db: &AppDatabase,
    input: BotGroupMemberInput,
) -> Result<BotGroupInfo, AppCommandError> {
    bot_group_service::add_member(&db.conn, input.group_id, input.bot_id)
        .await
        .inspect(|_| runtime::catalog_changed())
        .map_err(AppCommandError::from)
}

pub async fn remove_bot_group_member_core(
    db: &AppDatabase,
    input: BotGroupMemberInput,
) -> Result<BotGroupInfo, AppCommandError> {
    bot_group_service::remove_member(&db.conn, input.group_id, input.bot_id)
        .await
        .inspect(|_| runtime::catalog_changed())
        .map_err(AppCommandError::from)
}

pub async fn create_bot_group_topic_core(
    db: &AppDatabase,
    input: BotGroupTopicInput,
) -> Result<bot_group_service::BotGroupTopicInfo, AppCommandError> {
    bot_group_service::create_topic(&db.conn, input.group_id, input.title)
        .await
        .inspect(|_| runtime::catalog_changed())
        .map_err(AppCommandError::from)
}

pub async fn list_bot_group_messages_core(
    db: &AppDatabase,
    topic_id: i32,
) -> Result<Vec<BotGroupMessageInfo>, AppCommandError> {
    bot_group_service::list_messages(&db.conn, topic_id)
        .await
        .map_err(AppCommandError::from)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BotDeleteInput {
    pub target: BotDeleteTarget,
    pub expected_name: String,
}

pub async fn delete_bot_group_item_core(
    db: &AppDatabase,
    input: BotDeleteInput,
) -> Result<usize, AppCommandError> {
    let paused =
        bot_group_service::delete_bot_item(&db.conn, input.target, &input.expected_name).await?;
    let count = paused.len();
    runtime::items_deleted(paused);
    Ok(count)
}
