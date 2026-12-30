use std::sync::Arc;

use axum::{extract::Extension, Json};
use serde::Deserialize;

use crate::app_error::AppCommandError;
use crate::app_state::AppState;
use crate::commands::conversation_title::ConversationTitleContext;
use crate::commands::conversations as conv_commands;
use crate::db::service::conversation_service::archive::{self, ArchiveRequest, ArchiveState};
use crate::db::service::conversation_service::{ConversationPage, ConversationPageRequest};
use crate::models::*;

#[derive(Deserialize)]
pub struct SpaceParams {
    pub generations: Vec<String>,
}

pub async fn conversation_space(
    Extension(state): Extension<Arc<AppState>>,
    Json(args): Json<SpaceParams>,
) -> Result<Json<crate::commands::conversation_history_cache::space::Space>, AppCommandError> {
    use crate::commands::conversation_history_cache::space::space_core;
    Ok(Json(space_core(&state.db.conn, args.generations).await?))
}

#[derive(Deserialize)]
pub struct ArchiveParams {
    pub request: ArchiveRequest,
}

pub async fn conversation_archive(
    Extension(state): Extension<Arc<AppState>>,
    Json(args): Json<ArchiveParams>,
) -> Result<Json<ArchiveState>, AppCommandError> {
    Ok(Json(
        archive::execute(&state.db.conn, &state.emitter, args.request).await?,
    ))
}

#[derive(Deserialize)]
pub struct ConversationPageParams {
    pub params: ConversationPageRequest,
}

pub async fn list_conversations_page(
    Extension(state): Extension<Arc<AppState>>,
    Json(args): Json<ConversationPageParams>,
) -> Result<Json<ConversationPage>, AppCommandError> {
    let context = ConversationTitleContext {
        conn: &state.db.conn,
        emitter: &state.emitter,
        chat_channel_manager: &state.chat_channel_manager,
    };
    Ok(Json(
        conv_commands::list_conversations_page_core(&context, args.params).await?,
    ))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ListAllConversationsParams {
    pub folder_ids: Option<Vec<i32>>,
    pub agent_type: Option<AgentType>,
    pub search: Option<String>,
    pub sort_by: Option<String>,
    pub status: Option<String>,
    pub include_children: Option<bool>,
}

pub async fn list_all_conversations(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<ListAllConversationsParams>,
) -> Result<Json<Vec<DbConversationSummary>>, AppCommandError> {
    let title_context = ConversationTitleContext {
        conn: &state.db.conn,
        emitter: &state.emitter,
        chat_channel_manager: &state.chat_channel_manager,
    };
    Ok(Json(
        conv_commands::list_all_conversations_core(
            &title_context,
            conv_commands::ListAllConversationsOptions {
                folder_ids: params.folder_ids,
                agent_type: params.agent_type,
                search: params.search,
                sort_by: params.sort_by,
                status: params.status,
                include_children: params.include_children.unwrap_or(false),
            },
        )
        .await?,
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListChildConversationsParams {
    pub parent_conversation_id: i32,
}

pub async fn list_child_conversations(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<ListChildConversationsParams>,
) -> Result<Json<Vec<DbConversationSummary>>, AppCommandError> {
    Ok(Json(
        conv_commands::list_child_conversations_core(&state.db.conn, params.parent_conversation_id)
            .await?,
    ))
}

pub async fn list_opened_tabs(
    Extension(state): Extension<Arc<AppState>>,
) -> Result<Json<OpenedTabsSnapshot>, AppCommandError> {
    Ok(Json(
        conv_commands::list_opened_tabs_core(&state.db.conn).await?,
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOpenedTabsParams {
    pub items: Vec<OpenedTab>,
    pub expected_version: i64,
    pub origin: String,
}

pub async fn save_opened_tabs(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<SaveOpenedTabsParams>,
) -> Result<Json<SaveTabsOutcome>, AppCommandError> {
    Ok(Json(
        conv_commands::save_opened_tabs_core(
            &state.db.conn,
            &state.emitter,
            params.items,
            params.expected_version,
            params.origin,
        )
        .await?,
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListConversationsParams {
    pub agent_type: Option<AgentType>,
    pub search: Option<String>,
    pub sort_by: Option<String>,
    pub folder_path: Option<String>,
}

pub async fn list_conversations(
    Json(params): Json<ListConversationsParams>,
) -> Result<Json<Vec<ConversationSummary>>, AppCommandError> {
    let result = conv_commands::list_conversations(
        params.agent_type,
        params.search,
        params.sort_by,
        params.folder_path,
    )
    .await?;
    Ok(Json(result))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetConversationParams {
    pub agent_type: AgentType,
    pub conversation_id: String,
}

pub async fn get_conversation(
    Json(params): Json<GetConversationParams>,
) -> Result<Json<ConversationDetail>, AppCommandError> {
    let result = conv_commands::get_conversation(params.agent_type, params.conversation_id).await?;
    Ok(Json(result))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetFolderConversationParams {
    pub conversation_id: i32,
    pub before: Option<usize>,
    pub force_refresh: Option<bool>,
}

pub async fn get_folder_conversation(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<GetFolderConversationParams>,
) -> Result<Json<DbConversationDetail>, AppCommandError> {
    let db = &state.db;
    let result = conv_commands::get_folder_conversation_page_core(
        &db.conn,
        &state.connection_manager,
        &state.chat_channel_manager,
        &state.emitter,
        params.conversation_id,
        params.before,
        params.force_refresh.unwrap_or(false),
    )
    .await?;
    Ok(Json(result))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetConversationContextPrimerParams {
    pub conversation_id: i32,
}

pub async fn get_conversation_verifications(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<GetConversationContextPrimerParams>,
) -> Result<Json<Vec<serde_json::Value>>, AppCommandError> {
    Ok(Json(crate::acp::side_transcript::verifications(&state.db.conn, params.conversation_id).await?))
}

pub async fn get_conversation_context_primer(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<GetConversationContextPrimerParams>,
) -> Result<
    Json<crate::commands::conversation_context_primer::ConversationContextPrimer>,
    AppCommandError,
> {
    let result = conv_commands::get_conversation_context_primer_core(
        conv_commands::ContextPrimerSource {
            conn: &state.db.conn,
            manager: &state.connection_manager,
            chat_channel_manager: &state.chat_channel_manager,
            emitter: &state.emitter,
        },
        params.conversation_id,
    )
    .await?;
    Ok(Json(result))
}

pub async fn get_conversation_continuation_primer(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<GetConversationContextPrimerParams>,
) -> Result<
    Json<crate::commands::conversation_context_primer::ConversationContextPrimer>,
    AppCommandError,
> {
    let result = conv_commands::get_conversation_continuation_primer_core(
        conv_commands::ContextPrimerSource {
            conn: &state.db.conn,
            manager: &state.connection_manager,
            chat_channel_manager: &state.chat_channel_manager,
            emitter: &state.emitter,
        },
        params.conversation_id,
    )
    .await?;
    Ok(Json(result))
}

pub async fn list_folders() -> Result<Json<Vec<FolderInfo>>, AppCommandError> {
    let result = conv_commands::list_folders().await?;
    Ok(Json(result))
}

pub async fn get_stats() -> Result<Json<AgentStats>, AppCommandError> {
    let result = conv_commands::get_stats().await?;
    Ok(Json(result))
}

pub async fn get_sidebar_data() -> Result<Json<SidebarData>, AppCommandError> {
    let result = conv_commands::get_sidebar_data().await?;
    Ok(Json(result))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportLocalConversationsParams {
    pub folder_id: i32,
}

pub async fn import_local_conversations(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<ImportLocalConversationsParams>,
) -> Result<Json<ImportResult>, AppCommandError> {
    let title_context = ConversationTitleContext {
        conn: &state.db.conn,
        emitter: &state.emitter,
        chat_channel_manager: &state.chat_channel_manager,
    };
    Ok(Json(
        conv_commands::import_local_conversations_core(&title_context, params.folder_id).await?,
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateConversationParams {
    pub folder_id: i32,
    pub agent_type: AgentType,
    pub title: Option<String>,
}

pub async fn create_conversation(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<CreateConversationParams>,
) -> Result<Json<i32>, AppCommandError> {
    let db = &state.db;
    let result = conv_commands::create_conversation_core(
        &db.conn,
        params.folder_id,
        params.agent_type,
        params.title,
    )
    .await?;
    conv_commands::emit_conversation_upsert(&state.emitter, &db.conn, result).await;
    Ok(Json(result))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateChatConversationParams {
    pub agent_type: AgentType,
    pub title: Option<String>,
    /// Reuse an eagerly-created scratch dir (from `create_chat_dir`) instead of
    /// minting a new one, so the ACP cwd stays put across the first send.
    pub existing_dir: Option<String>,
}

pub async fn create_chat_conversation(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<CreateChatConversationParams>,
) -> Result<Json<conv_commands::CreateChatConversationResult>, AppCommandError> {
    let result = conv_commands::create_chat_conversation_core(
        &state.db.conn,
        &state.data_dir,
        params.agent_type,
        params.title,
        params.existing_dir.as_deref(),
    )
    .await?;
    conv_commands::emit_conversation_upsert(&state.emitter, &state.db.conn, result.conversation_id)
        .await;
    Ok(Json(result))
}

/// Eagerly create a chat-mode scratch directory (no DB rows) and return its
/// path. Web twin of the `create_chat_dir` Tauri command — lets the browser
/// client connect ACP at a real cwd the instant "no-folder mode" is selected.
pub async fn create_chat_dir(
    Extension(state): Extension<Arc<AppState>>,
) -> Result<Json<conv_commands::CreateChatDirResult>, AppCommandError> {
    let path = conv_commands::create_chat_dir_core(&state.data_dir)?;
    Ok(Json(conv_commands::CreateChatDirResult { path }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateConversationStatusParams {
    pub conversation_id: i32,
    pub status: String,
}

pub async fn update_conversation_status(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<UpdateConversationStatusParams>,
) -> Result<Json<()>, AppCommandError> {
    conv_commands::update_conversation_status_core(
        &state.db.conn,
        params.conversation_id,
        params.status,
    )
    .await?;
    let title_context = ConversationTitleContext {
        conn: &state.db.conn,
        emitter: &state.emitter,
        chat_channel_manager: &state.chat_channel_manager,
    };
    crate::commands::conversation_title::notify_current(&title_context, params.conversation_id)
        .await;
    Ok(Json(()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateConversationModelParams {
    pub conversation_id: i32,
    pub model: String,
}

pub async fn update_conversation_model(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<UpdateConversationModelParams>,
) -> Result<Json<()>, AppCommandError> {
    conv_commands::update_conversation_model_core(
        &state.db.conn,
        params.conversation_id,
        params.model,
    )
    .await?;
    conv_commands::emit_conversation_upsert(&state.emitter, &state.db.conn, params.conversation_id)
        .await;
    Ok(Json(()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateConversationTitleParams {
    pub conversation_id: i32,
    pub title: String,
}

pub async fn update_conversation_title(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<UpdateConversationTitleParams>,
) -> Result<Json<()>, AppCommandError> {
    let title_context = ConversationTitleContext {
        conn: &state.db.conn,
        emitter: &state.emitter,
        chat_channel_manager: &state.chat_channel_manager,
    };
    conv_commands::update_conversation_title_core(
        &title_context,
        params.conversation_id,
        params.title,
    )
    .await?;
    Ok(Json(()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateConversationPinnedParams {
    pub conversation_id: i32,
    pub pinned: bool,
}

pub async fn update_conversation_pinned(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<UpdateConversationPinnedParams>,
) -> Result<Json<()>, AppCommandError> {
    conv_commands::update_conversation_pinned_core(
        &state.db.conn,
        params.conversation_id,
        params.pinned,
    )
    .await?;
    conv_commands::emit_conversation_upsert(&state.emitter, &state.db.conn, params.conversation_id)
        .await;
    Ok(Json(()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteConversationParams {
    pub conversation_id: i32,
}

pub async fn delete_conversation(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<DeleteConversationParams>,
) -> Result<Json<()>, AppCommandError> {
    conv_commands::delete_conversation_with_cleanup_core(
        &state.emitter,
        &state.db.conn,
        params.conversation_id,
    )
    .await?;
    Ok(Json(()))
}
