use std::sync::Arc;

use axum::{
    extract::{DefaultBodyLimit, Extension},
    http::StatusCode,
    middleware::{self, Next},
    response::IntoResponse,
    routing::{any, get, post},
    Json, Router,
};

use crate::web::handlers::files::UPLOAD_MAX_BYTES;
use tower_http::cors::{Any, CorsLayer};

use super::shutdown::ShutdownSignal;
use super::static_assets::{self, StaticAssetSource};
use super::{auth, handlers, ws};
use crate::app_state::AppState;
use tracing::Instrument;

const INLINE_IMAGE_PROMPT_MAX_BODY_BYTES: usize = 256 * 1024 * 1024;

pub fn build_router(
    state: Arc<AppState>,
    token: String,
    static_source: StaticAssetSource,
    shutdown_signal: Arc<ShutdownSignal>,
) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let token_for_ws = token.clone();

    let api = Router::new()
        .route(
            "/conversation_share_action",
            post(handlers::conversation_share::action)
                .layer(DefaultBodyLimit::max(9 * 1024 * 1024)),
        )
        .route("/knowledge_folders", post(handlers::knowledge::folders))
        .route("/knowledge_files", post(handlers::knowledge::files))
        .route(
            "/knowledge_selection_get",
            post(handlers::knowledge::get_selection),
        )
        .route(
            "/knowledge_selection_set",
            post(handlers::knowledge::set_selection),
        )
        .route(
            "/knowledge_library_folders",
            post(handlers::knowledge_library::folders),
        )
        .route(
            "/knowledge_library_folder_create",
            post(handlers::knowledge_library::folder_create),
        )
        .route(
            "/knowledge_library_files",
            post(handlers::knowledge_library::files),
        )
        .route(
            "/knowledge_library_download",
            post(handlers::knowledge_library::file_download),
        )
        .route(
            "/knowledge_library_refresh",
            post(handlers::knowledge_library::refresh),
        )
        .route(
            "/knowledge_library_file_update",
            post(handlers::knowledge_library::file_update),
        )
        .route(
            "/knowledge_library_file_delete",
            post(handlers::knowledge_library::file_delete),
        )
        .route(
            "/knowledge_library_points",
            post(handlers::knowledge_library::points),
        )
        .route(
            "/knowledge_library_point_create",
            post(handlers::knowledge_library::point_create),
        )
        .route(
            "/knowledge_library_point_update",
            post(handlers::knowledge_library::point_update),
        )
        .route(
            "/knowledge_library_point_delete",
            post(handlers::knowledge_library::point_delete),
        )
        .route(
            "/knowledge_upload_begin",
            post(handlers::knowledge_library::begin),
        )
        .route(
            "/knowledge_upload_append",
            post(handlers::knowledge_library::append),
        )
        .route(
            "/knowledge_upload_start",
            post(handlers::knowledge_library::start),
        )
        .route(
            "/knowledge_upload_status",
            post(handlers::knowledge_library::status),
        )
        .route(
            "/knowledge_upload_abort",
            post(handlers::knowledge_library::abort),
        )
        .route(
            "/get_intelligent_ui_settings",
            post(handlers::intelligent_ui::settings),
        )
        .route(
            "/set_intelligent_ui_settings",
            post(handlers::intelligent_ui::set_settings),
        )
        .route(
            "/read_intelligent_ui_states",
            post(handlers::intelligent_ui::read),
        )
        .route(
            "/save_intelligent_ui_state",
            post(handlers::intelligent_ui::save),
        )
        .merge(handlers::computer_routes::routes())
        .route("/health", post(health_check))
        .route("/inspect_request_host", post(handlers::network_diagnostics::inspect_request_host))
        .route(
            "/get_network_traffic",
            post(handlers::network_diagnostics::get_network_traffic),
        )
        .route(
            "/measure_network_speed",
            post(handlers::network_diagnostics::measure_network_speed),
        )
        .route(
            "/fetch_remote_image",
            post(handlers::remote_image::fetch_remote_image),
        )
        .route(
            "/read_display_asset",
            post(handlers::display_assets::read_display_asset),
        )
        // ─── iyw account ───
        .route(
            "/iyw_account_auth",
            post(handlers::iyw_account::authenticate),
        )
        .route(
            "/iyw_account_get_wechat_qrcode",
            post(handlers::iyw_account::get_wechat_qrcode),
        )
        .route(
            "/iyw_account_poll_wechat_login",
            post(handlers::iyw_account::poll_wechat_login),
        )
        .route(
            "/iyw_account_login_with_password",
            post(handlers::iyw_account::login_with_password),
        )
        .route(
            "/iyw_account_get_profile",
            post(handlers::iyw_account::get_profile),
        )
        .route(
            "/iyw_account_list_models",
            post(handlers::iyw_account::list_models),
        )
        .route(
            "/iyw_account_models_by_type",
            post(handlers::iyw_account::models_by_type),
        )
        .route("/iyw_account_logout", post(handlers::iyw_account::logout))
        // ─── route groups ───
        .route(
            "/iyw_route_selection_get",
            post(handlers::route_groups::selection_get),
        )
        .route(
            "/iyw_route_selection_set",
            post(handlers::route_groups::selection_set),
        )
        // ─── model availability / defaults ───
        .route(
            "/iyw_model_availability_get",
            post(handlers::model_availability::get),
        )
        .route(
            "/iyw_model_availability_set",
            post(handlers::model_availability::set),
        )
        // ─── announcements ───
        .route(
            "/iyw_announcements_list",
            post(handlers::announcement::list),
        )
        .route(
            "/iyw_announcements_state_get",
            post(handlers::announcement::state_get),
        )
        .route(
            "/iyw_announcements_mark_read",
            post(handlers::announcement::mark_read),
        )
        .route(
            "/iyw_announcements_dismiss_today",
            post(handlers::announcement::dismiss_today),
        )
        // Debug endpoint: operator-facing snapshot of `EventBusMetrics`
        // (emit volume, lag/eviction counts, attach decision counts).
        // Sits behind the same auth middleware as every other route.
        .route(
            "/debug/event_metrics",
            get(handlers::event_metrics::get_event_metrics),
        )
        // ─── Conversations ───
        .route(
            "/list_conversations",
            post(handlers::conversations::list_conversations),
        )
        .route(
            "/get_conversation",
            post(handlers::conversations::get_conversation),
        )
        .route(
            "/list_all_conversations",
            post(handlers::conversations::list_all_conversations),
        )
        .route("/list_bot_profiles", post(handlers::bot_groups::list_bot_profiles))
        .route("/create_bot_profile", post(handlers::bot_groups::create_bot_profile))
        .route("/update_bot_profile", post(handlers::bot_groups::update_bot_profile))
        .route("/list_bot_groups", post(handlers::bot_groups::list_bot_groups))
        .route("/get_conversation_bot_group", post(handlers::bot_groups::get_conversation_bot_group))
        .route("/add_conversation_bot", post(handlers::bot_groups::add_conversation_bot))
        .route("/create_bot_group", post(handlers::bot_groups::create_bot_group))
        .route("/update_bot_group", post(handlers::bot_groups::update_bot_group))
        .route("/add_bot_group_member", post(handlers::bot_groups::add_bot_group_member))
        .route("/remove_bot_group_member", post(handlers::bot_groups::remove_bot_group_member))
        .route("/create_bot_group_topic", post(handlers::bot_groups::create_bot_group_topic))
        .route("/delete_bot_group_item", post(handlers::bot_groups::delete_bot_group_item))
        .route("/list_bot_group_messages", post(handlers::bot_groups::list_bot_group_messages))
        .route(
            "/bot_group_start_run",
            post(handlers::bot_groups::start_run)
                .layer(DefaultBodyLimit::max(crate::commands::bot_groups::MAX_REQUEST_BYTES)),
        )
        .route("/bot_group_get_active_runs", post(handlers::bot_groups::active_runs))
        .route("/bot_group_get_run_history", post(handlers::bot_groups::run_history))
        .route("/bot_group_stop_run", post(handlers::bot_groups::stop_run))
        .route(
            "/conversation_space",
            post(handlers::conversations::conversation_space),
        )
        .route(
            "/conversation_archive",
            post(handlers::conversations::conversation_archive),
        )
        .route(
            "/list_conversations_page",
            post(handlers::conversations::list_conversations_page),
        )
        .route(
            "/list_child_conversations",
            post(handlers::conversations::list_child_conversations),
        )
        .route(
            "/get_performance_stats",
            post(handlers::performance::get_performance_stats),
        )
        .route(
            "/get_idle_agent_settings",
            post(handlers::performance::get_idle_agent_settings),
        )
        .route(
            "/set_idle_agent_settings",
            post(handlers::performance::set_idle_agent_settings),
        )
        .route(
            "/end_agent_runtime_session",
            post(handlers::performance::end_agent_runtime_session),
        )
        .route(
            "/get_usage_dashboard",
            post(handlers::usage::get_usage_dashboard),
        )
        .route(
            "/get_delegation_settings",
            post(handlers::delegation::get_delegation_settings),
        )
        .route(
            "/get_agent_concurrency_settings",
            post(handlers::agent_concurrency::get_agent_concurrency_settings),
        )
        .route(
            "/set_delegation_settings",
            post(handlers::delegation::set_delegation_settings),
        )
        .route(
            "/set_agent_concurrency_settings",
            post(handlers::agent_concurrency::set_agent_concurrency_settings),
        )
        .route(
            "/get_feedback_settings",
            post(handlers::feedback::get_feedback_settings),
        )
        .route(
            "/set_feedback_settings",
            post(handlers::feedback::set_feedback_settings),
        )
        // ─── User memory ───
        .route(
            "/account_memory",
            post(handlers::user_memory_entries::account_memory),
        )
        .route(
            "/clear_user_memory",
            post(handlers::user_memory_entries::clear_user_memory),
        )
        .route(
            "/get_user_memory_retrieval_models",
            post(handlers::user_memory_entries::get_user_memory_retrieval_models),
        )
        .route(
            "/set_user_memory_cloud_config",
            post(handlers::user_memory_entries::set_user_memory_cloud_config),
        )
        .route(
            "/append_user_memory_direct",
            post(handlers::user_memory::append_user_memory_direct),
        )
        .route(
            "/correct_user_memory",
            post(handlers::user_memory::correct_user_memory),
        )
        .route(
            "/get_user_memory_settings",
            post(handlers::user_memory::get_user_memory_settings),
        )
        .route(
            "/list_user_memory_entries",
            post(handlers::user_memory_entries::list_user_memory_entries),
        )
        .route(
            "/set_user_memory_entry_status",
            post(handlers::user_memory_entries::set_user_memory_entry_status),
        )
        .route(
            "/preview_memory_governance",
            post(handlers::user_memory_entries::preview_memory_governance),
        )
        .route(
            "/apply_memory_governance",
            post(handlers::user_memory_entries::apply_memory_governance),
        )
        .route(
            "/forget_user_memory",
            post(handlers::user_memory_entries::forget_user_memory),
        )
        .route(
            "/get_user_memory_semantic_status",
            post(handlers::user_memory_entries::get_user_memory_semantic_status),
        )
        .route(
            "/set_user_memory_semantic_enabled",
            post(handlers::user_memory_entries::set_user_memory_semantic_enabled),
        )
        .route(
            "/get_user_memory_maintenance",
            post(handlers::user_memory_maintenance::get_user_memory_maintenance),
        )
        .route(
            "/run_user_memory_maintenance",
            post(handlers::user_memory_maintenance::run_user_memory_maintenance),
        )
        .route(
            "/resolve_user_memory_review",
            post(handlers::user_memory_maintenance::resolve_user_memory_review),
        )
        .route(
            "/preview_user_memory_migration",
            post(handlers::user_memory_maintenance::preview_user_memory_migration),
        )
        .route(
            "/reconcile_user_memory_migration",
            post(handlers::user_memory_maintenance::reconcile_user_memory_migration),
        )
        .route(
            "/get_user_memory_authority",
            post(handlers::user_memory_authority::get_user_memory_authority),
        )
        .route(
            "/prepare_user_memory_authority",
            post(handlers::user_memory_authority::prepare_user_memory_authority),
        )
        .route(
            "/activate_user_memory_authority",
            post(handlers::user_memory_authority::activate_user_memory_authority),
        )
        .route(
            "/get_user_memory_history",
            post(handlers::user_memory_authority::get_user_memory_history),
        )
        .route(
            "/get_user_memory_receipts",
            post(handlers::user_memory_authority::get_user_memory_receipts),
        )
        .route(
            "/record_memory_recall_feedback",
            post(handlers::user_memory_authority::record_memory_recall_feedback),
        )
        .route(
            "/get_memory_effectiveness",
            post(handlers::user_memory_authority::get_memory_effectiveness),
        )
        .route(
            "/get_user_memory_reconciliation",
            post(handlers::user_memory_reconcile::get_user_memory_reconciliation),
        )
        .route(
            "/resolve_user_memory_file",
            post(handlers::user_memory_reconcile::resolve_user_memory_file),
        )
        .route(
            "/restore_user_memory_authority",
            post(handlers::user_memory_reconcile::restore_user_memory_authority),
        )
        .route(
            "/prepare_user_memory_semantic",
            post(handlers::user_memory_entries::prepare_user_memory_semantic),
        )
        .route(
            "/preview_user_memory_semantic",
            post(handlers::user_memory_entries::preview_user_memory_semantic),
        )
        .route(
            "/get_user_memory_learning",
            post(handlers::user_memory_learning::get_user_memory_learning),
        )
        .route(
            "/set_user_memory_learning",
            post(handlers::user_memory_learning::set_user_memory_learning),
        )
        .route(
            "/refresh_user_memory_views",
            post(handlers::user_memory_learning::refresh_user_memory_views),
        )
        .route(
            "/update_user_memory_settings",
            post(handlers::user_memory::update_user_memory_settings),
        )
        .route(
            "/list_user_memory_candidates",
            post(handlers::user_memory::list_user_memory_candidates),
        )
        .route(
            "/resolve_user_memory_candidate",
            post(handlers::user_memory::resolve_user_memory_candidate),
        )
        .route(
            "/delete_user_memory_candidate",
            post(handlers::user_memory::delete_user_memory_candidate),
        )
        .route(
            "/get_user_memory_harvest_status",
            post(handlers::user_memory::get_user_memory_harvest_status),
        )
        .route(
            "/rescan_user_memory_harvest",
            post(handlers::user_memory::rescan_user_memory_harvest),
        )
        .route(
            "/rebuild_user_memory_candidate_index",
            post(handlers::user_memory::rebuild_user_memory_candidate_index),
        )
        .route(
            "/submit_session_feedback",
            post(handlers::feedback::submit_session_feedback),
        )
        .route(
            "/submit_agent_input",
            post(handlers::agent_input::submit_agent_input)
                .layer(DefaultBodyLimit::max(INLINE_IMAGE_PROMPT_MAX_BODY_BYTES)),
        )
        .route(
            "/queue_agent_input",
            post(handlers::agent_input::queue_agent_input)
                .layer(DefaultBodyLimit::max(INLINE_IMAGE_PROMPT_MAX_BODY_BYTES)),
        )
        .route(
            "/list_agent_inputs",
            post(handlers::agent_input::list_agent_inputs),
        )
        .route(
            "/revise_agent_input",
            post(handlers::agent_input::revise_agent_input)
                .layer(DefaultBodyLimit::max(INLINE_IMAGE_PROMPT_MAX_BODY_BYTES)),
        )
        .route(
            "/delete_agent_input",
            post(handlers::agent_input::delete_agent_input),
        )
        .route(
            "/retry_agent_input",
            post(handlers::agent_input::retry_agent_input),
        )
        .route(
            "/reorder_agent_inputs",
            post(handlers::agent_input::reorder_agent_inputs),
        )
        .route(
            "/force_agent_inputs_through",
            post(handlers::agent_input::force_agent_inputs_through),
        )
        .route(
            "/resume_agent_inputs",
            post(handlers::agent_input::resume_agent_inputs),
        )
        .route(
            "/get_question_settings",
            post(handlers::question::get_question_settings),
        )
        .route(
            "/set_question_settings",
            post(handlers::question::set_question_settings),
        )
        .route(
            "/get_session_info_settings",
            post(handlers::session_info::get_session_info_settings),
        )
        .route(
            "/list_task_artifacts",
            post(handlers::task_artifacts::list_task_artifacts),
        )
        .route(
            "/delete_task_artifacts",
            post(handlers::task_artifacts::delete_task_artifacts),
        )
        .route(
            "/get_artifact_notification_mode",
            post(handlers::artifact_notifications::get_artifact_notification_mode),
        )
        .route(
            "/set_artifact_notification_mode",
            post(handlers::artifact_notifications::set_artifact_notification_mode),
        )
        .route(
            "/list_artifact_channel_targets",
            post(handlers::artifact_notifications::list_artifact_channel_targets),
        )
        .route(
            "/send_artifact_to_channels",
            post(handlers::artifact_notifications::send_artifact_to_channels),
        )
        .route(
            "/get_session_config_reconcile_diagnostics",
            post(handlers::session_config::get_session_config_reconcile_diagnostics),
        )
        .route(
            "/set_session_info_settings",
            post(handlers::session_info::set_session_info_settings),
        )
        .route(
            "/get_folder_conversation",
            post(handlers::conversations::get_folder_conversation),
        )
        .route("/get_conversation_verifications", post(handlers::conversations::get_conversation_verifications))
        .route(
            "/get_conversation_context_primer",
            post(handlers::conversations::get_conversation_context_primer),
        )
        .route(
            "/get_conversation_continuation_primer",
            post(handlers::conversations::get_conversation_continuation_primer),
        )
        .route(
            "/list_opened_tabs",
            post(handlers::conversations::list_opened_tabs),
        )
        .route(
            "/save_opened_tabs",
            post(handlers::conversations::save_opened_tabs),
        )
        .route(
            "/import_local_conversations",
            post(handlers::conversations::import_local_conversations),
        )
        .route("/list_folders", post(handlers::conversations::list_folders))
        .route("/get_stats", post(handlers::conversations::get_stats))
        .route(
            "/get_sidebar_data",
            post(handlers::conversations::get_sidebar_data),
        )
        .route(
            "/create_conversation",
            post(handlers::conversations::create_conversation),
        )
        .route(
            "/create_chat_conversation",
            post(handlers::conversations::create_chat_conversation),
        )
        .route(
            "/create_chat_dir",
            post(handlers::conversations::create_chat_dir),
        )
        .route(
            "/update_conversation_status",
            post(handlers::conversations::update_conversation_status),
        )
        .route(
            "/update_conversation_model",
            post(handlers::conversations::update_conversation_model),
        )
        .route(
            "/update_conversation_title",
            post(handlers::conversations::update_conversation_title),
        )
        .route(
            "/update_conversation_pinned",
            post(handlers::conversations::update_conversation_pinned),
        )
        .route(
            "/delete_conversation",
            post(handlers::conversations::delete_conversation),
        )
        // ─── Folders ───
        .route(
            "/load_folder_history",
            post(handlers::folders::load_folder_history),
        )
        .route(
            "/list_open_folders",
            post(handlers::folders::list_open_folders),
        )
        .route(
            "/list_open_folder_details",
            post(handlers::folders::list_open_folder_details),
        )
        .route(
            "/list_all_folder_details",
            post(handlers::folders::list_all_folder_details),
        )
        .route("/get_folder", post(handlers::folders::get_folder))
        .route("/open_folder", post(handlers::folders::open_folder))
        .route(
            "/open_worktree_folder",
            post(handlers::folders::open_worktree_folder),
        )
        .route(
            "/resolve_worktree_folder",
            post(handlers::folders::resolve_worktree_folder),
        )
        .route(
            "/open_folder_by_id",
            post(handlers::folders::open_folder_by_id),
        )
        .route(
            "/remove_folder_from_workspace",
            post(handlers::folders::remove_folder_from_workspace),
        )
        .route("/reorder_folders", post(handlers::folders::reorder_folders))
        .route(
            "/update_folder_color",
            post(handlers::folders::update_folder_color),
        )
        .route(
            "/update_folder_default_agent",
            post(handlers::folders::update_folder_default_agent),
        )
        .route(
            "/add_folder_to_history",
            post(handlers::folders::add_folder_to_history),
        )
        .route(
            "/remove_folder_from_history",
            post(handlers::folders::remove_folder_from_history),
        )
        .route(
            "/create_folder_directory",
            post(handlers::folders::create_folder_directory),
        )
        .route("/get_git_branch", post(handlers::folders::get_git_branch))
        .route("/get_git_head", post(handlers::folders::get_git_head))
        .route(
            "/get_home_directory",
            post(handlers::folders::get_home_directory),
        )
        .route(
            "/list_directory_entries",
            post(handlers::folders::list_directory_entries),
        )
        .route(
            "/list_directory_with_files",
            post(handlers::folders::list_directory_with_files),
        )
        .route("/get_file_tree", post(handlers::folders::get_file_tree))
        .route(
            "/start_workspace_state_stream",
            post(handlers::workspace_state::start_workspace_state_stream),
        )
        .route(
            "/stop_workspace_state_stream",
            post(handlers::workspace_state::stop_workspace_state_stream),
        )
        .route(
            "/get_workspace_snapshot",
            post(handlers::workspace_state::get_workspace_snapshot),
        )
        // ─── Window navigation ───
        .route(
            "/open_settings_window",
            post(handlers::folders::open_settings_window),
        )
        .route(
            "/open_commit_window",
            post(handlers::folders::open_commit_window),
        )
        .route(
            "/open_merge_window",
            post(handlers::folders::open_merge_window),
        )
        .route(
            "/open_stash_window",
            post(handlers::folders::open_stash_window),
        )
        .route(
            "/open_push_window",
            post(handlers::folders::open_push_window),
        )
        // ─── Git (pure) ───
        .route("/git_status", post(handlers::git::git_status))
        .route("/git_init", post(handlers::git::git_init))
        .route("/git_log", post(handlers::git::git_log))
        .route(
            "/git_list_all_branches",
            post(handlers::git::git_list_all_branches),
        )
        .route("/git_list_branches", post(handlers::git::git_list_branches))
        .route(
            "/git_commit_branches",
            post(handlers::git::git_commit_branches),
        )
        .route("/git_show_file", post(handlers::git::git_show_file))
        .route("/git_diff", post(handlers::git::git_diff))
        .route(
            "/git_diff_with_branch",
            post(handlers::git::git_diff_with_branch),
        )
        .route("/git_show_diff", post(handlers::git::git_show_diff))
        .route("/git_list_remotes", post(handlers::git::git_list_remotes))
        .route("/git_add_remote", post(handlers::git::git_add_remote))
        .route("/git_remove_remote", post(handlers::git::git_remove_remote))
        .route(
            "/git_set_remote_url",
            post(handlers::git::git_set_remote_url),
        )
        .route("/git_new_branch", post(handlers::git::git_new_branch))
        .route("/git_checkout", post(handlers::git::git_checkout))
        .route("/git_reset", post(handlers::git::git_reset))
        .route("/git_merge", post(handlers::git::git_merge))
        .route("/git_rebase", post(handlers::git::git_rebase))
        .route("/git_worktree_add", post(handlers::git::git_worktree_add))
        .route("/git_push_info", post(handlers::git::git_push_info))
        .route(
            "/git_start_pull_merge",
            post(handlers::git::git_start_pull_merge),
        )
        .route(
            "/git_has_merge_head",
            post(handlers::git::git_has_merge_head),
        )
        .route("/git_is_tracked", post(handlers::git::git_is_tracked))
        .route("/git_rollback_file", post(handlers::git::git_rollback_file))
        .route("/git_add_files", post(handlers::git::git_add_files))
        .route(
            "/git_list_conflicts",
            post(handlers::git::git_list_conflicts),
        )
        .route(
            "/git_conflict_file_versions",
            post(handlers::git::git_conflict_file_versions),
        )
        .route(
            "/git_resolve_conflict",
            post(handlers::git::git_resolve_conflict),
        )
        .route(
            "/git_abort_operation",
            post(handlers::git::git_abort_operation),
        )
        .route(
            "/git_continue_operation",
            post(handlers::git::git_continue_operation),
        )
        .route("/git_stash_push", post(handlers::git::git_stash_push))
        .route("/git_stash_pop", post(handlers::git::git_stash_pop))
        .route("/git_stash_list", post(handlers::git::git_stash_list))
        .route("/git_stash_apply", post(handlers::git::git_stash_apply))
        .route("/git_stash_drop", post(handlers::git::git_stash_drop))
        .route("/git_stash_clear", post(handlers::git::git_stash_clear))
        .route("/git_stash_show", post(handlers::git::git_stash_show))
        // ─── Git (remote) ───
        .route("/git_pull", post(handlers::git::git_pull))
        .route("/git_push", post(handlers::git::git_push))
        .route("/git_fetch", post(handlers::git::git_fetch))
        .route("/git_commit", post(handlers::git::git_commit))
        .route("/git_fetch_remote", post(handlers::git::git_fetch_remote))
        .route("/git_delete_branch", post(handlers::git::git_delete_branch))
        .route(
            "/git_delete_remote_branch",
            post(handlers::git::git_delete_remote_branch),
        )
        // ─── Files ───
        .route(
            "/open_office_preview",
            post(crate::office_watch::preview_session::open_handler),
        )
        .route(
            "/close_office_preview",
            post(crate::office_watch::preview_session::close_handler),
        )
        .route(
            "/renew_office_preview",
            post(crate::office_watch::preview_session::renew_handler),
        )
        .route(
            "/open_preview_resource",
            post(crate::preview_resources::open_handler),
        )
        .route(
            "/open_url_preview_resource",
            post(crate::preview_resources::open_url_handler),
        )
        .route(
            "/close_preview_resource",
            post(crate::preview_resources::close_handler),
        )
        .route(
            "/renew_preview_resource",
            post(crate::preview_resources::renew_handler),
        )
        .route(
            "/read_file_preview",
            post(handlers::files::read_file_preview),
        )
        .route("/read_file_base64", post(handlers::files::read_file_base64))
        .route(
            "/prepare_conversation_file",
            post(handlers::chat_image::prepare_conversation_file),
        )
        .route(
            "/prepare_chat_image",
            post(handlers::chat_image::prepare_chat_image),
        )
        .route(
            "/read_workspace_file_base64",
            post(handlers::files::read_workspace_file_base64),
        )
        .route(
            "/workspace_file_exists",
            post(handlers::files::workspace_file_exists),
        )
        .route(
            "/read_file_for_edit",
            post(handlers::files::read_file_for_edit),
        )
        .route(
            "/save_file_content",
            post(handlers::files::save_file_content),
        )
        .route("/save_file_copy", post(handlers::files::save_file_copy))
        .route(
            "/rename_file_tree_entry",
            post(handlers::files::rename_file_tree_entry),
        )
        .route(
            "/delete_file_tree_entry",
            post(handlers::files::delete_file_tree_entry),
        )
        .route(
            "/create_file_tree_entry",
            post(handlers::files::create_file_tree_entry),
        )
        .route(
            "/upload_attachment",
            // `UPLOAD_MAX_BYTES` is the *file payload* limit; the
            // raw multipart body also carries boundary markers, the
            // `Content-Disposition` headers, and the `session_id` field —
            // ~256-512 bytes of overhead. Without this layer, axum's default
            // matching `DefaultBodyLimit` rejects a maximum-sized file
            // before our handler ever sees a chunk. Pad by 64KiB so the
            // handler's own chunk-summing check (in `files.rs`) stays the
            // authoritative size boundary.
            post(handlers::files::upload_attachment)
                .layer(DefaultBodyLimit::max(UPLOAD_MAX_BYTES as usize + 64 * 1024)),
        )
        .route(
            "/upload_chat_image",
            post(handlers::chat_image_upload::upload_chat_image).layer(DefaultBodyLimit::max(
                crate::commands::chat_image::CHAT_IMAGE_SOURCE_MAX_BYTES as usize + 64 * 1024,
            )),
        )
        // ─── Workspace files (web upload/download) ───
        //
        // Issue #179: when iyw-claw runs in server mode the user has no
        // native file dialog, so they need HTTP endpoints to move files
        // between the browser and the workspace. The upload handler
        // streams to a same-dir staging file then renames into place;
        // the download handlers stream files and walk-then-zip whole
        // directories. Disable axum's default multipart body limit here:
        // workspace files are user-owned bytes moving between the user's
        // browser and filesystem, not model-context attachments.
        .route(
            "/upload_workspace_file",
            post(handlers::workspace_files::upload_workspace_file)
                .layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/workspace_download_ticket",
            post(handlers::workspace_files::create_download_ticket),
        )
        // ─── Backup & restore ───
        //
        // Export builds an archive and returns a download ticket; restore
        // uploads the archive once (body limit disabled — it can be large),
        // then inspects + stages it by reference. The data swap happens on the
        // next process start; the client follows up with `restart_app`.
        .route(
            "/backup_create_ticket",
            post(handlers::backup::backup_create_ticket),
        )
        .route(
            "/backup_upload",
            post(handlers::backup::backup_upload).layer(DefaultBodyLimit::disable()),
        )
        .route("/backup_inspect", post(handlers::backup::backup_inspect))
        .route(
            "/backup_scan_external_conflicts",
            post(handlers::backup::backup_scan_external_conflicts),
        )
        .route(
            "/backup_restore_stage",
            post(handlers::backup::backup_restore_stage),
        )
        .route("/backup_cancel", post(handlers::backup::backup_cancel))
        .route(
            "/download_workspace_file",
            post(handlers::workspace_files::download_workspace_file),
        )
        .route(
            "/download_workspace_dir",
            post(handlers::workspace_files::download_workspace_dir),
        )
        // ─── Folder commands ───
        .route(
            "/list_folder_commands",
            post(handlers::folder_commands::list_folder_commands),
        )
        .route(
            "/create_folder_command",
            post(handlers::folder_commands::create_folder_command),
        )
        .route(
            "/update_folder_command",
            post(handlers::folder_commands::update_folder_command),
        )
        .route(
            "/delete_folder_command",
            post(handlers::folder_commands::delete_folder_command),
        )
        .route(
            "/reorder_folder_commands",
            post(handlers::folder_commands::reorder_folder_commands),
        )
        .route(
            "/bootstrap_folder_commands_from_package_json",
            post(handlers::folder_commands::bootstrap_folder_commands_from_package_json),
        )
        // ─── MCP ───
        .route("/mcp_scan_local", post(handlers::mcp::mcp_scan_local))
        .route(
            "/mcp_list_marketplaces",
            post(handlers::mcp::mcp_list_marketplaces),
        )
        .route(
            "/mcp_conversation_get",
            post(handlers::mcp::mcp_conversation_get),
        )
        .route("/mcp_oauth_begin", post(handlers::mcp::mcp_oauth_begin))
        .route("/mcp_market_install_begin", post(handlers::mcp_install::begin))
        .route("/mcp_market_install_list", post(handlers::mcp_install::list))
        .route("/mcp_market_install_status", post(handlers::mcp_install::status))
        .route("/mcp_market_install_cancel", post(handlers::mcp_install::cancel))
        .route("/mcp_oauth_status", post(handlers::mcp::mcp_oauth_status))
        .route("/mcp_oauth_cancel", post(handlers::mcp::mcp_oauth_cancel))
        .route("/mcp_connector_check", post(handlers::mcp_auth::check))
        .route("/mcp_cli_begin", post(handlers::mcp_auth::begin))
        .route("/mcp_cli_cancel", post(handlers::mcp_auth::cancel))
        .route("/mcp_cli_logout", post(handlers::mcp_auth::logout))
        .route("/plugin_preparation_get", post(handlers::plugin_preparation::read))
        .route("/plugin_preparation_configure", post(handlers::plugin_preparation::configure))
        .route("/plugin_preparation_account", post(handlers::plugin_preparation::account))
        .route("/plugin_recovery_inspect",post(handlers::plugin_recovery::inspect))
        .route("/plugin_recovery_apply",post(handlers::plugin_recovery::apply))
        .route("/plugin_versions_list",post(handlers::plugin_history::list))
        .route("/plugin_version_inspect",post(handlers::plugin_history::inspect))
        .route("/plugin_version_apply",post(handlers::plugin_history::apply))
        .route("/plugin_remove_inspect",post(handlers::plugin_remove::inspect))
        .route("/plugin_remove_apply",post(handlers::plugin_remove::apply))
        .route("/plugin_remove_status",post(handlers::plugin_remove::status))
        .route("/plugin_remove_cleanup",post(handlers::plugin_remove::cleanup))
        .route("/plugin_remove_recover",post(handlers::plugin_remove::recover))
        .route("/plugin_preparation_approve", post(handlers::plugin_preparation::approve))
        .route("/plugin_preparation_disable", post(handlers::plugin_preparation::disable))
        .route("/plugin_preparation_check", post(handlers::plugin_preparation::check))
        .route(
            "/mcp_conversation_set",
            post(handlers::mcp::mcp_conversation_set),
        )
        .route(
            "/mcp_search_marketplace",
            post(handlers::mcp::mcp_search_marketplace),
        )
        .route("/connector_market_user_request",post(handlers::mcp::connector_market_user_request))
        .route(
            "/mcp_get_marketplace_server_detail",
            post(handlers::mcp::mcp_get_marketplace_server_detail),
        )
        .route(
            "/mcp_install_from_marketplace",
            post(handlers::mcp::mcp_install_from_marketplace),
        )
        .route(
            "/mcp_upsert_local_server",
            post(handlers::mcp::mcp_upsert_local_server),
        )
        .route(
            "/mcp_set_server_enabled",
            post(handlers::mcp::mcp_set_server_enabled),
        )
        .route(
            "/mcp_set_server_apps",
            post(handlers::mcp::mcp_set_server_apps),
        )
        .route("/mcp_remove_server", post(handlers::mcp::mcp_remove_server))
        // ─── Version control settings ───
        .route("/detect_git", post(handlers::version_control::detect_git))
        .route(
            "/test_git_path",
            post(handlers::version_control::test_git_path),
        )
        .route(
            "/get_git_settings",
            post(handlers::version_control::get_git_settings),
        )
        .route(
            "/update_git_settings",
            post(handlers::version_control::update_git_settings),
        )
        .route(
            "/get_github_accounts",
            post(handlers::version_control::get_github_accounts),
        )
        .route(
            "/update_github_accounts",
            post(handlers::version_control::update_github_accounts),
        )
        .route(
            "/validate_github_token",
            post(handlers::version_control::validate_github_token),
        )
        .route(
            "/save_account_token",
            post(handlers::version_control::save_account_token),
        )
        .route(
            "/get_account_token",
            post(handlers::version_control::get_account_token),
        )
        .route(
            "/delete_account_token",
            post(handlers::version_control::delete_account_token),
        )
        // ─── System settings ───
        .route(
            "/get_system_proxy_settings",
            post(handlers::system_settings::get_system_proxy_settings),
        )
        .route(
            "/update_system_proxy_settings",
            post(handlers::system_settings::update_system_proxy_settings),
        )
        .route(
            "/update_system_language_settings",
            post(handlers::system_settings::update_system_language_settings),
        )
        // ─── Agent storage ───
        .route(
            "/get_agent_storage_status",
            post(handlers::agent_storage::get_agent_storage_status),
        )
        .route(
            "/validate_agent_storage_root",
            post(handlers::agent_storage::validate_agent_storage_root),
        )
        .route(
            "/initialize_agent_storage",
            post(handlers::agent_storage::initialize_agent_storage),
        )
        .route(
            "/update_agent_profile_override",
            post(handlers::agent_storage::update_agent_profile_override),
        )
        .route(
            "/migrate_agent_storage",
            post(handlers::agent_storage::migrate_agent_storage),
        )
        // ─── Logging ───
        .route(
            "/get_log_settings",
            post(handlers::logging::get_log_settings),
        )
        .route(
            "/set_log_settings",
            post(handlers::logging::set_log_settings),
        )
        .route("/get_recent_logs", post(handlers::logging::get_recent_logs))
        .route("/list_log_files", post(handlers::logging::list_log_files))
        .route("/read_log_file", post(handlers::logging::read_log_file))
        .route(
            "/report_frontend_event",
            post(handlers::logging::report_frontend_event),
        )
        .route(
            "/get_log_report_context",
            post(handlers::log_report::get_log_report_context),
        )
        .route(
            "/submit_log_report",
            post(handlers::log_report::submit_log_report).layer(DefaultBodyLimit::max(
                crate::commands::log_report::MAX_REQUEST_BYTES,
            )),
        )
        // ─── ACP ───
        .route(
            "/acp_get_agent_status",
            post(handlers::acp::acp_get_agent_status),
        )
        .route("/acp_list_agents", post(handlers::acp::acp_list_agents))
        .route(
            "/agent_version_center_snapshot",
            post(handlers::agent_version_center::snapshot),
        )
        .route(
            "/agent_version_center_refresh",
            post(handlers::agent_version_center::refresh),
        )
        .route(
            "/agent_version_center_agent_history",
            post(handlers::agent_version_center::agent_history),
        )
        .route(
            "/agent_version_center_tool_history",
            post(handlers::agent_version_center::tool_history),
        )
        .route(
            "/agent_version_center_set_agent_pin",
            post(handlers::agent_version_center::set_agent_pin),
        )
        .route(
            "/agent_version_center_set_tool_pin",
            post(handlers::agent_version_center::set_tool_pin),
        )
        .route(
            "/agent_version_center_install_tool",
            post(handlers::agent_version_center::install_tool),
        )
        .route(
            "/agent_version_center_install_agent",
            post(handlers::agent_version_center::install_agent),
        )
        .route(
            "/agent_version_center_switch_agent",
            post(handlers::agent_version_center::switch_agent),
        )
        .route(
            "/agent_version_center_rollback_agent",
            post(handlers::agent_version_center::rollback_agent),
        )
        .route(
            "/capability_policy_snapshot",
            post(handlers::capability_policy::snapshot),
        )
        .route(
            "/capability_policy_refresh",
            post(handlers::capability_policy::refresh),
        )
        .route(
            "/capability_preference_list",
            post(handlers::capability_policy::list_preferences),
        )
        .route(
            "/capability_preference_set",
            post(handlers::capability_policy::set_preference),
        )
        .route(
            "/capability_policy_decision",
            post(handlers::capability_policy::decision),
        )
        .route("/acp_connect", post(handlers::acp::acp_connect))
        .route(
            "/acp_prepare_session",
            post(handlers::acp_prepared::prepare),
        )
        .route(
            "/acp_cancel_prepared_session",
            post(handlers::acp_prepared::cancel),
        )
        .route(
            "/acp_reserve_prepared_workspace",
            post(handlers::acp_prepared::reserve_workspace),
        )
        .route("/acp_disconnect", post(handlers::acp::acp_disconnect))
        .route(
            "/acp_disconnect_for_replacement",
            post(handlers::acp::acp_disconnect_for_replacement),
        )
        .route(
            "/acp_disconnect_for_replacement_detailed",
            post(handlers::acp::acp_disconnect_for_replacement_detailed),
        )
        .route(
            "/acp_touch_connection",
            post(handlers::acp::acp_touch_connection),
        )
        .route(
            "/acp_prompt",
            post(handlers::acp::acp_prompt)
                .layer(DefaultBodyLimit::max(INLINE_IMAGE_PROMPT_MAX_BODY_BYTES)),
        )
        .route("/acp_preflight", post(handlers::acp::acp_preflight))
        .route("/acp_set_mode", post(handlers::acp::acp_set_mode))
        .route(
            "/acp_set_config_option",
            post(handlers::acp::acp_set_config_option),
        )
        .route(
            "/acp_describe_agent_options",
            post(handlers::acp::acp_describe_agent_options),
        )
        .route("/acp_cancel", post(handlers::acp::acp_cancel))
        .route(
            "/acp_runtime_tasks",
            post(handlers::runtime_tasks::snapshot),
        )
        .route(
            "/acp_runtime_task_detail",
            post(handlers::runtime_tasks::detail),
        )
        .route(
            "/acp_control_runtime_task",
            post(handlers::runtime_tasks::control),
        )
        .route("/acp_fork", post(handlers::acp::acp_fork))
        .route("/list_permission_decisions", post(handlers::acp::list_permission_decisions))
        .route("/resume_delegation", post(handlers::delegation::resume_delegation))
        .route("/acp_side_question", post(handlers::acp::acp_side_question))
        .route(
            "/acp_respond_permission",
            post(handlers::acp::acp_respond_permission),
        )
        .route("/acp_respond_html", post(handlers::acp::acp_respond_html))
        .route(
            "/acp_answer_question",
            post(handlers::acp::acp_answer_question),
        )
        .route(
            "/acp_respond_channel_confirmation",
            post(handlers::acp::acp_respond_channel_confirmation),
        )
        .route(
            "/acp_list_connections",
            post(handlers::acp::acp_list_connections),
        )
        .route(
            "/acp_get_session_snapshot",
            post(handlers::acp::acp_get_session_snapshot),
        )
        .route(
            "/acp_get_session_snapshot_by_conversation",
            post(handlers::acp::acp_get_session_snapshot_by_conversation),
        )
        .route(
            "/acp_find_connection_for_conversation",
            post(handlers::acp::acp_find_connection_for_conversation),
        )
        .route(
            "/acp_clear_binary_cache",
            post(handlers::acp::acp_clear_binary_cache),
        )
        .route(
            "/acp_update_agent_preferences",
            post(handlers::acp::acp_update_agent_preferences),
        )
        .route(
            "/acp_update_agent_env",
            post(handlers::acp::acp_update_agent_env),
        )
        .route(
            "/acp_update_agent_config",
            post(handlers::acp::acp_update_agent_config),
        )
        .route(
            "/acp_update_hermes_config",
            post(handlers::acp::acp_update_hermes_config),
        )
        .route(
            "/acp_update_kimi_code_config",
            post(handlers::acp::acp_update_kimi_code_config),
        )
        .route(
            "/acp_fetch_kimi_models",
            post(handlers::acp::acp_fetch_kimi_models),
        )
        .route(
            "/acp_update_pi_config",
            post(handlers::acp::acp_update_pi_config),
        )
        .route(
            "/acp_load_pi_config",
            post(handlers::acp::acp_load_pi_config),
        )
        .route(
            "/acp_validate_pi_command",
            post(handlers::acp::acp_validate_pi_command),
        )
        .route(
            "/acp_install_pi_binary",
            post(handlers::acp::acp_install_pi_binary),
        )
        .route(
            "/acp_uninstall_pi_binary",
            post(handlers::acp::acp_uninstall_pi_binary),
        )
        .route(
            "/acp_download_agent_binary",
            post(handlers::acp::acp_download_agent_binary),
        )
        .route(
            "/acp_install_uv_tool",
            post(handlers::acp::acp_install_uv_tool),
        )
        .route(
            "/acp_detect_agent_local_version",
            post(handlers::acp::acp_detect_agent_local_version),
        )
        .route(
            "/acp_prepare_npx_agent",
            post(handlers::acp::acp_prepare_npx_agent),
        )
        .route(
            "/acp_uninstall_agent",
            post(handlers::acp::acp_uninstall_agent),
        )
        .route(
            "/acp_reorder_agents",
            post(handlers::acp::acp_reorder_agents),
        )
        .route(
            "/acp_list_agent_skills",
            post(handlers::acp::acp_list_agent_skills),
        )
        .route(
            "/acp_read_agent_skill",
            post(handlers::acp::acp_read_agent_skill),
        )
        .route(
            "/acp_take_over_agent_skill",
            post(handlers::acp::acp_take_over_agent_skill),
        )
        .route(
            "/acp_save_agent_skill",
            post(handlers::acp::acp_save_agent_skill).layer(DefaultBodyLimit::max(
                crate::commands::acp::MAX_SKILL_IMPORT_REQUEST_BYTES,
            )),
        )
        .route(
            "/acp_set_agent_skill_enabled",
            post(handlers::acp::acp_set_agent_skill_enabled),
        )
        .route(
            "/skill_inventory_list",
            post(handlers::skill_inventory::list),
        )
        .route(
            "/skill_activation_set",
            post(handlers::skill_inventory::set_activation),
        )
        .route(
            "/skill_take_over",
            post(handlers::skill_inventory::take_over),
        )
        .route(
            "/skill_reconcile",
            post(handlers::skill_inventory::reconcile),
        )
        .route(
            "/acp_delete_agent_skill",
            post(handlers::acp::acp_delete_agent_skill),
        )
        .route(
            "/opencode_list_plugins",
            post(handlers::acp::opencode_list_plugins),
        )
        .route(
            "/opencode_provider_catalog",
            post(handlers::acp::opencode_provider_catalog),
        )
        .route(
            "/opencode_install_plugins",
            post(handlers::acp::opencode_install_plugins),
        )
        .route(
            "/opencode_uninstall_plugin",
            post(handlers::acp::opencode_uninstall_plugin),
        )
        .route(
            "/codex_request_device_code",
            post(handlers::acp::codex_request_device_code),
        )
        .route(
            "/codex_poll_device_code",
            post(handlers::acp::codex_poll_device_code),
        )
        // ─── Managed skills ───
        .route(
            "/managed_skills_get_global_state",
            post(handlers::managed_skills::managed_skills_get_global_state),
        )
        .route(
            "/managed_skills_set_global_enabled",
            post(handlers::managed_skills::managed_skills_set_global_enabled),
        )
        .route(
            "/managed_skills_get_family_state",
            post(handlers::managed_skills::managed_skills_get_family_state),
        )
        .route(
            "/managed_skills_set_skill_enabled",
            post(handlers::managed_skills::managed_skills_set_skill_enabled),
        )
        .route(
            "/managed_skills_reconcile_family",
            post(handlers::managed_skills::managed_skills_reconcile_family),
        )
        // ─── System skill releases ───
        .route(
            "/system_skills_update_state",
            post(handlers::system_skills::state),
        )
        .route(
            "/system_skills_check_update",
            post(handlers::system_skills::check_update),
        )
        .route(
            "/system_skills_apply_update",
            post(handlers::system_skills::apply_update),
        )
        .route(
            "/system_skills_rollback",
            post(handlers::system_skills::rollback),
        )
        .route(
            "/get_skill_auto_update_settings",
            post(handlers::system_settings::get_skill_auto_update_settings),
        )
        .route(
            "/update_skill_auto_update_settings",
            post(handlers::system_settings::update_skill_auto_update_settings),
        )
        .route("/update_center_inventory", post(handlers::update_center::inventory))
        .route("/update_center_operation", post(handlers::update_center::operation))
        // ─── Skill market ───
        .route("/skill_market_list", post(handlers::skill_market::list))
        .route(
            "/skill_market_categories",
            post(handlers::skill_market::categories),
        )
        .route(
            "/skill_market_check_updates",
            post(handlers::skill_market::check_updates),
        )
        .route("/skill_market_detail", post(handlers::skill_market::detail))
        .route(
            "/skill_market_list_versions",
            post(handlers::skill_market::versions),
        )
        .route(
            "/skill_market_publish",
            post(handlers::skill_market::publish).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/skill_market_check_publication",
            post(handlers::skill_market::check_publication),
        )
        .route(
            "/skill_market_add_version",
            post(handlers::skill_market::add_version).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/skill_market_update_metadata",
            post(handlers::skill_market::update_metadata),
        )
        .route("/skill_market_delete", post(handlers::skill_market::delete))
        .route(
            "/skill_market_install",
            post(handlers::skill_market::install),
        )
        .route(
            "/skill_market_uninstall",
            post(handlers::skill_market::uninstall),
        )
        .route(
            "/skill_market_rebuild_artifact",
            post(handlers::skill_market::rebuild_artifact),
        )
        .route("/plugin_app_open", post(handlers::plugin_apps::open))
        .route("/plugin_app_catalog",post(handlers::plugin_apps::catalog))
        .route("/plugin_app_sync",post(handlers::plugin_apps::sync))
        .route("/plugin_app_launch",post(handlers::plugin_apps::launch))
        .route("/plugin_app_draft",post(handlers::plugin_apps::draft))
        .route(
            "/plugin_openfilm_studio",
            post(handlers::plugin_apps::open_studio),
        )
        .route(
            "/plugin_app_message",
            post(handlers::plugin_apps::message).layer(DefaultBodyLimit::max(
                crate::plugin_runtime::app_host::MAX_MESSAGE_BYTES + 64 * 1024,
            )),
        )
        .route(
            "/plugin_app_teardown",
            post(handlers::plugin_apps::teardown),
        )
        .route("/scenarios_catalog", post(handlers::scenarios::catalog))
        .route(
            "/scenario_cases_catalog",
            post(handlers::scenarios::cases_catalog),
        )
        .route(
            "/scenario_case_detail",
            post(handlers::scenarios::case_detail),
        )
        // ─── Experts ───
        .route("/experts_list", post(handlers::experts::experts_list))
        .route(
            "/experts_get_install_status",
            post(handlers::experts::experts_get_install_status),
        )
        .route(
            "/experts_list_all_install_statuses",
            post(handlers::experts::experts_list_all_install_statuses),
        )
        .route(
            "/experts_link_to_agent",
            post(handlers::experts::experts_link_to_agent),
        )
        .route(
            "/experts_apply_links",
            post(handlers::experts::experts_apply_links),
        )
        .route(
            "/experts_unlink_from_agent",
            post(handlers::experts::experts_unlink_from_agent),
        )
        .route(
            "/experts_read_content",
            post(handlers::experts::experts_read_content),
        )
        .route(
            "/experts_open_central_dir",
            post(handlers::experts::experts_open_central_dir),
        )
        // ─── Internet tools ───
        // ─── Office tools ───
        .route(
            "/officecli_detect",
            post(handlers::office_tools::officecli_detect),
        )
        .route(
            "/officecli_bootstrap",
            post(handlers::office_tools::officecli_bootstrap),
        )
        .route(
            "/runtime_bootstrap",
            post(handlers::runtime_bootstrap::runtime_bootstrap),
        )
        .route(
            "/bootstrap_init_status",
            post(handlers::runtime_bootstrap::bootstrap_init_status),
        )
        .route(
            "/bootstrap_initialize",
            post(handlers::runtime_bootstrap::bootstrap_initialize),
        )
        .route(
            "/officecli_install",
            post(handlers::office_tools::officecli_install),
        )
        .route(
            "/officecli_uninstall",
            post(handlers::office_tools::officecli_uninstall),
        )
        .route(
            "/officecli_list_skills",
            post(handlers::office_tools::officecli_list_skills),
        )
        .route(
            "/officecli_sync_skills",
            post(handlers::office_tools::officecli_sync_skills),
        )
        .route(
            "/officecli_skill_link_to_agent",
            post(handlers::office_tools::officecli_skill_link_to_agent),
        )
        .route(
            "/officecli_skill_unlink_from_agent",
            post(handlers::office_tools::officecli_skill_unlink_from_agent),
        )
        .route(
            "/officecli_skill_get_install_status",
            post(handlers::office_tools::officecli_skill_get_install_status),
        )
        .route(
            "/officecli_skill_list_all_install_statuses",
            post(handlers::office_tools::officecli_skill_list_all_install_statuses),
        )
        .route(
            "/officecli_skill_apply_links",
            post(handlers::office_tools::officecli_skill_apply_links),
        )
        .route(
            "/officecli_skill_read_content",
            post(handlers::office_tools::officecli_skill_read_content),
        )
        .route(
            "/officecli_render_html",
            post(handlers::office_tools::officecli_render_html),
        )
        .route(
            "/start_office_watch",
            post(handlers::office_tools::start_office_watch),
        )
        .route(
            "/stop_office_watch",
            post(handlers::office_tools::stop_office_watch),
        )
        // ─── Web Server ───
        .route(
            "/get_web_server_status",
            post(handlers::web_server::get_web_server_status),
        )
        .route(
            "/get_web_service_config",
            post(handlers::web_server::get_web_service_config),
        )
        .route(
            "/update_web_service_config",
            post(handlers::web_server::update_web_service_config),
        )
        .route(
            "/start_web_server",
            post(handlers::web_server::start_web_server),
        )
        .route(
            "/stop_web_server",
            post(handlers::web_server::stop_web_server),
        )
        .route(
            "/probe_web_service_port",
            post(handlers::web_server::probe_web_service_port),
        )
        .route(
            "/check_app_update",
            post(handlers::web_server::check_app_update),
        )
        .route(
            "/get_app_release_history",
            post(handlers::web_server::get_app_release_history),
        )
        .route(
            "/app_update_status",
            post(handlers::web_server::app_update_status),
        )
        .route(
            "/app_update_state",
            post(handlers::app_update::app_update_state),
        )
        .route(
            "/perform_app_update",
            post(handlers::app_update::perform_app_update),
        )
        .route("/restart_app", post(handlers::app_update::restart_app))
        .route("/relaunch_app", post(handlers::app_update::relaunch_app))
        .route("/rollback_app", post(handlers::app_update::rollback_app))
        // ─── Chat Channels ───
        .route(
            "/list_chat_channels",
            post(handlers::chat_channel::list_chat_channels),
        )
        .route(
            "/create_chat_channel",
            post(handlers::chat_channel::create_chat_channel),
        )
        .route(
            "/update_chat_channel",
            post(handlers::chat_channel::update_chat_channel),
        )
        .route(
            "/delete_chat_channel",
            post(handlers::chat_channel::delete_chat_channel),
        )
        .route(
            "/save_chat_channel_token",
            post(handlers::chat_channel::save_chat_channel_token),
        )
        .route(
            "/get_chat_channel_has_token",
            post(handlers::chat_channel::get_chat_channel_has_token),
        )
        .route(
            "/delete_chat_channel_token",
            post(handlers::chat_channel::delete_chat_channel_token),
        )
        .route(
            "/connect_chat_channel",
            post(handlers::chat_channel::connect_chat_channel),
        )
        .route(
            "/disconnect_chat_channel",
            post(handlers::chat_channel::disconnect_chat_channel),
        )
        .route(
            "/test_chat_channel",
            post(handlers::chat_channel::test_chat_channel),
        )
        .route(
            "/get_chat_channel_status",
            post(handlers::chat_channel::get_chat_channel_status),
        )
        .route(
            "/get_chat_channel_readiness",
            post(handlers::chat_channel::get_chat_channel_readiness),
        )
        .route(
            "/quick_check_chat_channel",
            post(handlers::chat_channel::quick_check_chat_channel),
        )
        .route(
            "/full_loop_chat_channel",
            post(handlers::chat_channel::full_loop_chat_channel),
        )
        .route(
            "/list_chat_channel_messages",
            post(handlers::chat_channel::list_chat_channel_messages),
        )
        .route(
            "/list_chat_channel_conversations",
            post(handlers::chat_channel_runtime::list_conversations),
        )
        .route(
            "/get_chat_channel_conversation_runtime",
            post(handlers::chat_channel_runtime::get_runtime),
        )
        .route(
            "/get_chat_command_prefix",
            post(handlers::chat_channel::get_chat_command_prefix),
        )
        .route(
            "/set_chat_command_prefix",
            post(handlers::chat_channel::set_chat_command_prefix),
        )
        .route(
            "/get_chat_event_filter",
            post(handlers::chat_channel::get_chat_event_filter),
        )
        .route(
            "/set_chat_event_filter",
            post(handlers::chat_channel::set_chat_event_filter),
        )
        .route(
            "/get_chat_event_webhooks",
            post(handlers::chat_channel::get_chat_event_webhooks),
        )
        .route(
            "/set_chat_event_webhooks",
            post(handlers::chat_channel::set_chat_event_webhooks),
        )
        .route(
            "/get_chat_message_language",
            post(handlers::chat_channel::get_chat_message_language),
        )
        .route(
            "/set_chat_message_language",
            post(handlers::chat_channel::set_chat_message_language),
        )
        .route(
            "/get_chat_natural_router_config",
            post(handlers::chat_channel::get_chat_natural_router_config),
        )
        .route(
            "/set_chat_natural_router_config",
            post(handlers::chat_channel::set_chat_natural_router_config),
        )
        .route(
            "/save_chat_natural_router_api_key",
            post(handlers::chat_channel::save_chat_natural_router_api_key),
        )
        .route(
            "/delete_chat_natural_router_api_key",
            post(handlers::chat_channel::delete_chat_natural_router_api_key),
        )
        .route(
            "/start_chat_channel_qr",
            post(handlers::chat_channel::start_chat_channel_qr),
        )
        .route(
            "/poll_chat_channel_qr",
            post(handlers::chat_channel::poll_chat_channel_qr),
        )
        .route(
            "/cancel_chat_channel_qr",
            post(handlers::chat_channel::cancel_chat_channel_qr),
        )
        .route(
            "/weixin_get_qrcode",
            post(handlers::chat_channel::weixin_get_qrcode),
        )
        .route(
            "/wecom_get_auth_status",
            post(handlers::chat_channel::wecom_get_auth_status),
        )
        .route(
            "/wecom_start_auth",
            post(handlers::chat_channel::wecom_start_auth),
        )
        .route(
            "/weixin_check_qrcode",
            post(handlers::chat_channel::weixin_check_qrcode),
        )
        // ─── Model Providers ───
        .route(
            "/list_model_providers",
            post(handlers::model_provider::list_model_providers),
        )
        .route(
            "/create_model_provider",
            post(handlers::model_provider::create_model_provider),
        )
        .route(
            "/update_model_provider",
            post(handlers::model_provider::update_model_provider),
        )
        .route(
            "/delete_model_provider",
            post(handlers::model_provider::delete_model_provider),
        )
        // ─── Quick Messages ───
        .route(
            "/quick_messages_list",
            post(handlers::quick_messages::quick_messages_list),
        )
        .route(
            "/quick_messages_create",
            post(handlers::quick_messages::quick_messages_create),
        )
        .route(
            "/quick_messages_update",
            post(handlers::quick_messages::quick_messages_update),
        )
        .route(
            "/quick_messages_delete",
            post(handlers::quick_messages::quick_messages_delete),
        )
        .route(
            "/quick_messages_reorder",
            post(handlers::quick_messages::quick_messages_reorder),
        )
        // ─── Automations ───
        .route(
            "/automation_list",
            post(handlers::automation::automation_list),
        )
        .route(
            "/automation_template_list",
            post(handlers::automation::automation_template_list),
        )
        .route(
            "/automation_get",
            post(handlers::automation::automation_get),
        )
        .route(
            "/automation_runs",
            post(handlers::automation::automation_runs),
        )
        .route(
            "/automation_create",
            post(handlers::automation::automation_create),
        )
        .route(
            "/automation_update",
            post(handlers::automation::automation_update),
        )
        .route(
            "/automation_set_enabled",
            post(handlers::automation::automation_set_enabled),
        )
        .route(
            "/automation_delete",
            post(handlers::automation::automation_delete),
        )
        .route(
            "/automation_mark_seen",
            post(handlers::automation::automation_mark_seen),
        )
        .route(
            "/automation_compute_next_run",
            post(handlers::automation::automation_compute_next_run),
        )
        .route(
            "/automation_draft_from_conversation",
            post(handlers::automation::automation_draft_from_conversation),
        )
        .route(
            "/automation_run_now",
            post(handlers::automation::automation_run_now),
        )
        .route(
            "/automation_cancel_run",
            post(handlers::automation::automation_cancel_run),
        )
        .route(
            "/automation_run_history",
            post(handlers::automation::automation_run_history),
        )
        .route(
            "/automation_retry_run",
            post(handlers::automation::automation_retry_run),
        )
        .route(
            "/automation_retry_runs",
            post(handlers::automation::automation_retry_runs),
        )
        .route(
            "/automation_get_run",
            post(handlers::automation::automation_get_run),
        )
        // ─── Terminal ───
        .route("/terminal_spawn", post(handlers::terminal::terminal_spawn))
        .route("/terminal_write", post(handlers::terminal::terminal_write))
        .route(
            "/terminal_resize",
            post(handlers::terminal::terminal_resize),
        )
        .route("/terminal_kill", post(handlers::terminal::terminal_kill))
        .route("/terminal_list", post(handlers::terminal::terminal_list))
        // Catch-all
        .fallback(api_not_found)
        .layer(middleware::from_fn(move |req, next| {
            auth::require_token(req, next, token.clone())
        }));

    // Public endpoints — no token required.
    // The login page needs to read the user's preferred language before
    // authenticating so it can render in their chosen locale.
    let public_api = Router::new()
        .route(
            "/preview_resource/{id}/{*name}",
            get(crate::preview_resources::serve),
        )
        .route(
            "/wecom_agent_callback/{channel_id}/{callback_path}",
            get(handlers::wecom_agent_callback::verify_callback)
                .post(handlers::wecom_agent_callback::receive_callback)
                .layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route(
            "/get_system_language_settings",
            post(handlers::system_settings::get_system_language_settings),
        )
        .route(
            "/workspace_download/{ticket}",
            get(handlers::workspace_files::consume_download_ticket),
        )
        .route(
            "/backup_download/{ticket}",
            get(handlers::backup::backup_download),
        )
        // Office watch preview proxy (server mode): the iframe can't carry a
        // Bearer header, so these self-authenticate via a per-watch `?cap=`
        // capability + an SSRF port whitelist. `any` so OPTIONS (CORS preflight)
        // and POST (officecli's /api/edit, /api/selection) reach the handler,
        // not just GET. See `handlers::office_watch_proxy`.
        .route(
            "/office-watch-proxy/{port}",
            any(handlers::office_watch_proxy::proxy_root),
        )
        .route(
            "/office-watch-proxy/{port}/",
            any(handlers::office_watch_proxy::proxy_root),
        )
        .route(
            "/office-watch-proxy/{port}/{*rest}",
            any(handlers::office_watch_proxy::proxy),
        );

    // Wrap every API request in an `http` span (method, path, request id) so a
    // single request's logs — including auth rejections — are correlatable in
    // the viewer. `.instrument()` the downstream future; never `.enter()` across
    // an await, which corrupts the span stack.
    //
    // Layer order: the protected router's `auth::require_token` layer was added
    // (above) BEFORE this `.layer()`, and this layer is applied to the MERGED
    // router, so it is the OUTERMOST layer. The instrumented `next.run(req)`
    // future therefore wraps routing + auth + handler — auth-reject logs land
    // inside the `http` span.
    let api = public_api.merge(api).layer(middleware::from_fn(
        |req: axum::extract::Request, next: Next| async move {
            let method = req.method().clone();
            let path = if req.uri().path().contains("/preview_resource/") {
                "/preview_resource/[redacted]".to_string()
            } else {
                req.uri().path().to_string()
            };
            let request_id = uuid::Uuid::new_v4();
            let span = tracing::info_span!("http", %method, %path, %request_id);
            next.run(req).instrument(span).await
        },
    ));

    // WebSocket route (auth via Sec-WebSocket-Protocol)
    let ws_route = Router::new()
        .route("/ws/events", get(ws::ws_handler))
        .layer(middleware::from_fn(move |req, next| {
            auth::require_token(req, next, token_for_ws.clone())
        }));

    let router = Router::new().nest("/api", api).merge(ws_route);
    static_assets::mount(router, static_source)
        .layer(cors)
        .layer(Extension(state))
        .layer(Extension(shutdown_signal))
}

async fn health_check() -> impl IntoResponse {
    // Include the running version so the upgrade UI can confirm — using only a
    // local signal — that a restart actually landed on the new version (and
    // wasn't auto-rolled-back by the supervisor) without depending on the
    // remote update manifest.
    Json(serde_json::json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

async fn api_not_found(uri: axum::http::Uri) -> impl IntoResponse {
    let command = uri.path().trim_start_matches('/');
    tracing::info!("[WEB] Unimplemented API endpoint: {}", command);
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(serde_json::json!({
            "code": "not_implemented",
            "message": format!("API endpoint '{}' is not available in web mode", command),
        })),
    )
}
