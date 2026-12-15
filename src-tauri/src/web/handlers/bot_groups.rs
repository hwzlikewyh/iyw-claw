use std::sync::Arc;

use axum::{extract::Extension, Json};

use crate::app_error::AppCommandError;
use crate::app_state::AppState;
use crate::commands::bot_groups as commands;

pub async fn delete_bot_group_item(
    Extension(state): Extension<Arc<AppState>>,
    Json(request): Json<InputRequest<commands::BotDeleteInput>>,
) -> Result<Json<usize>, AppCommandError> {
    Ok(Json(
        commands::delete_bot_group_item_core(&state.db, request.input).await?,
    ))
}

pub async fn list_bot_profiles(
    Extension(state): Extension<Arc<AppState>>,
) -> Result<Json<Vec<commands::BotProfileInfo>>, AppCommandError> {
    Ok(Json(commands::list_bot_profiles_core(&state.db).await?))
}

pub async fn create_bot_profile(
    Extension(state): Extension<Arc<AppState>>,
    Json(request): Json<InputRequest<commands::BotProfileInput>>,
) -> Result<Json<commands::BotProfileInfo>, AppCommandError> {
    Ok(Json(
        commands::create_bot_profile_core(&state.db, request.input).await?,
    ))
}

pub async fn update_bot_profile(
    Extension(state): Extension<Arc<AppState>>,
    Json(request): Json<InputRequest<commands::BotProfileUpdateInput>>,
) -> Result<Json<commands::BotProfileInfo>, AppCommandError> {
    Ok(Json(
        commands::update_bot_profile_core(&state.db, request.input).await?,
    ))
}

pub async fn list_bot_groups(
    Extension(state): Extension<Arc<AppState>>,
) -> Result<Json<Vec<commands::BotGroupInfo>>, AppCommandError> {
    Ok(Json(commands::list_bot_groups_core(&state.db).await?))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationIdInput {
    pub conversation_id: i32,
}

pub async fn get_conversation_bot_group(
    Extension(state): Extension<Arc<AppState>>,
    Json(request): Json<ConversationIdInput>,
) -> Result<Json<Option<commands::BotGroupInfo>>, AppCommandError> {
    Ok(Json(
        commands::get_conversation_bot_group_core(&state.db, request.conversation_id).await?,
    ))
}

pub async fn add_conversation_bot(
    Extension(state): Extension<Arc<AppState>>,
    Json(request): Json<InputRequest<commands::ConversationBotInput>>,
) -> Result<Json<commands::BotGroupInfo>, AppCommandError> {
    Ok(Json(
        commands::add_conversation_bot_core(&state.db, request.input).await?,
    ))
}

pub async fn create_bot_group(
    Extension(state): Extension<Arc<AppState>>,
    Json(request): Json<InputRequest<commands::BotGroupCreateInput>>,
) -> Result<Json<commands::BotGroupInfo>, AppCommandError> {
    Ok(Json(
        commands::create_bot_group_core(&state.db, request.input).await?,
    ))
}

pub async fn update_bot_group(
    Extension(state): Extension<Arc<AppState>>,
    Json(request): Json<InputRequest<commands::BotGroupUpdateInput>>,
) -> Result<Json<commands::BotGroupInfo>, AppCommandError> {
    Ok(Json(
        commands::update_bot_group_core(&state.db, request.input).await?,
    ))
}

pub async fn add_bot_group_member(
    Extension(state): Extension<Arc<AppState>>,
    Json(request): Json<InputRequest<commands::BotGroupMemberInput>>,
) -> Result<Json<commands::BotGroupInfo>, AppCommandError> {
    Ok(Json(
        commands::add_bot_group_member_core(&state.db, request.input).await?,
    ))
}

pub async fn remove_bot_group_member(
    Extension(state): Extension<Arc<AppState>>,
    Json(request): Json<InputRequest<commands::BotGroupMemberInput>>,
) -> Result<Json<commands::BotGroupInfo>, AppCommandError> {
    Ok(Json(
        commands::remove_bot_group_member_core(&state.db, request.input).await?,
    ))
}

pub async fn create_bot_group_topic(
    Extension(state): Extension<Arc<AppState>>,
    Json(request): Json<InputRequest<commands::BotGroupTopicInput>>,
) -> Result<Json<commands::BotGroupTopicInfo>, AppCommandError> {
    Ok(Json(
        commands::create_bot_group_topic_core(&state.db, request.input).await?,
    ))
}

pub async fn list_bot_group_messages(
    Extension(state): Extension<Arc<AppState>>,
    Json(input): Json<TopicIdInput>,
) -> Result<Json<Vec<commands::BotGroupMessageInfo>>, AppCommandError> {
    Ok(Json(
        commands::list_bot_group_messages_core(&state.db, input.topic_id).await?,
    ))
}

pub async fn start_run(
    Extension(state): Extension<Arc<AppState>>,
    Json(request): Json<InputRequest<commands::BotGroupRunStartInput>>,
) -> Result<Json<commands::BotGroupRunInfo>, AppCommandError> {
    Ok(Json(
        commands::bot_group_start_run_core(&state.db, request.input).await?,
    ))
}

pub async fn active_runs(
    Extension(state): Extension<Arc<AppState>>,
    Json(input): Json<TopicIdInput>,
) -> Result<Json<Vec<commands::BotGroupRunInfo>>, AppCommandError> {
    Ok(Json(
        commands::bot_group_get_active_runs_core(&state.db, input.topic_id).await?,
    ))
}

pub async fn run_history(
    Extension(state): Extension<Arc<AppState>>,
    Json(input): Json<TopicIdInput>,
) -> Result<Json<Vec<commands::BotGroupRunInfo>>, AppCommandError> {
    Ok(Json(
        commands::bot_group_get_run_history_core(&state.db, input.topic_id).await?,
    ))
}

pub async fn stop_run(
    Extension(state): Extension<Arc<AppState>>,
    Json(input): Json<RunIdInput>,
) -> Result<Json<Vec<String>>, AppCommandError> {
    Ok(Json(
        commands::bot_group_stop_run_core(&state.db, input.run_id).await?,
    ))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicIdInput {
    pub topic_id: i32,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunIdInput {
    pub run_id: i32,
}

#[derive(serde::Deserialize)]
pub struct InputRequest<T> {
    pub input: T,
}
