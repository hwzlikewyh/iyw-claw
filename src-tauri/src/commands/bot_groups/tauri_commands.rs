use tauri::State;

use crate::app_error::AppCommandError;
use crate::db::AppDatabase;

use super::*;

#[tauri::command]
pub async fn delete_bot_group_item(
    db: State<'_, AppDatabase>,
    input: BotDeleteInput,
) -> Result<usize, AppCommandError> {
    delete_bot_group_item_core(&db, input).await
}

#[tauri::command]
pub async fn list_bot_profiles(
    db: State<'_, AppDatabase>,
) -> Result<Vec<BotProfileInfo>, AppCommandError> {
    list_bot_profiles_core(&db).await
}

#[tauri::command]
pub async fn create_bot_profile(
    db: State<'_, AppDatabase>,
    input: BotProfileInput,
) -> Result<BotProfileInfo, AppCommandError> {
    create_bot_profile_core(&db, input).await
}

#[tauri::command]
pub async fn update_bot_profile(
    db: State<'_, AppDatabase>,
    input: BotProfileUpdateInput,
) -> Result<BotProfileInfo, AppCommandError> {
    update_bot_profile_core(&db, input).await
}

#[tauri::command]
pub async fn list_bot_groups(
    db: State<'_, AppDatabase>,
) -> Result<Vec<BotGroupInfo>, AppCommandError> {
    list_bot_groups_core(&db).await
}

#[tauri::command]
pub async fn get_conversation_bot_group(
    db: State<'_, AppDatabase>,
    conversation_id: i32,
) -> Result<Option<BotGroupInfo>, AppCommandError> {
    get_conversation_bot_group_core(&db, conversation_id).await
}

#[tauri::command]
pub async fn add_conversation_bot(
    db: State<'_, AppDatabase>,
    input: ConversationBotInput,
) -> Result<BotGroupInfo, AppCommandError> {
    add_conversation_bot_core(&db, input).await
}

#[tauri::command]
pub async fn create_bot_group(
    db: State<'_, AppDatabase>,
    input: BotGroupCreateInput,
) -> Result<BotGroupInfo, AppCommandError> {
    create_bot_group_core(&db, input).await
}

#[tauri::command]
pub async fn update_bot_group(
    db: State<'_, AppDatabase>,
    input: BotGroupUpdateInput,
) -> Result<BotGroupInfo, AppCommandError> {
    update_bot_group_core(&db, input).await
}

#[tauri::command]
pub async fn add_bot_group_member(
    db: State<'_, AppDatabase>,
    input: BotGroupMemberInput,
) -> Result<BotGroupInfo, AppCommandError> {
    add_bot_group_member_core(&db, input).await
}

#[tauri::command]
pub async fn remove_bot_group_member(
    db: State<'_, AppDatabase>,
    input: BotGroupMemberInput,
) -> Result<BotGroupInfo, AppCommandError> {
    remove_bot_group_member_core(&db, input).await
}

#[tauri::command]
pub async fn create_bot_group_topic(
    db: State<'_, AppDatabase>,
    input: BotGroupTopicInput,
) -> Result<BotGroupTopicInfo, AppCommandError> {
    create_bot_group_topic_core(&db, input).await
}

#[tauri::command]
pub async fn list_bot_group_messages(
    db: State<'_, AppDatabase>,
    topic_id: i32,
) -> Result<Vec<BotGroupMessageInfo>, AppCommandError> {
    list_bot_group_messages_core(&db, topic_id).await
}

#[tauri::command]
pub async fn bot_group_start_run(
    db: State<'_, AppDatabase>,
    input: BotGroupRunStartInput,
) -> Result<BotGroupRunInfo, AppCommandError> {
    bot_group_start_run_core(&db, input).await
}

#[tauri::command]
pub async fn bot_group_get_active_runs(
    db: State<'_, AppDatabase>,
    topic_id: i32,
) -> Result<Vec<BotGroupRunInfo>, AppCommandError> {
    bot_group_get_active_runs_core(&db, topic_id).await
}

#[tauri::command]
pub async fn bot_group_get_run_history(
    db: State<'_, AppDatabase>,
    topic_id: i32,
) -> Result<Vec<BotGroupRunInfo>, AppCommandError> {
    bot_group_get_run_history_core(&db, topic_id).await
}

#[tauri::command]
pub async fn bot_group_stop_run(
    db: State<'_, AppDatabase>,
    run_id: i32,
) -> Result<Vec<String>, AppCommandError> {
    bot_group_stop_run_core(&db, run_id).await
}
