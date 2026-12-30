use std::collections::{HashMap, HashSet};

use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

use crate::app_error::AppCommandError;
use crate::commands::conversation_context_primer::{
    build_context_primer, build_continuation_context_primer, ConversationContextPrimer,
};
use crate::db::entities::folder::FolderKind;
use crate::db::entities::{automation_run, conversation};
use crate::db::error::DbError;
use crate::db::service::{
    conversation_service, conversation_session_segment_service, folder_service, import_service,
    tab_service,
};
#[cfg(feature = "tauri-runtime")]
use crate::db::AppDatabase;
use crate::models::*;
use crate::parsers::codex::CodexParser;
use crate::parsers::{history_parsers, parser_for_agent, path_eq_for_matching, ParseError};
use crate::web::event_bridge::{
    emit_event, ConversationChange, EventEmitter, TabsChanged, CONVERSATION_CHANGED_EVENT,
    TABS_CHANGED_EVENT,
};

use super::conversation_title::{self, ConversationTitleContext};

#[cfg(feature = "tauri-runtime")]
mod archive;
#[cfg(feature = "tauri-runtime")]
pub use archive::*;
mod pages;
mod search;
#[path = "conversation_prompt_receipts.rs"]
mod prompt_receipts;
pub(crate) use pages::list_conversations_page_core;
#[cfg(feature = "tauri-runtime")]
pub use pages::*;

#[derive(Default)]
pub(crate) struct ListAllConversationsOptions {
    pub(crate) folder_ids: Option<Vec<i32>>,
    pub(crate) agent_type: Option<AgentType>,
    pub(crate) search: Option<String>,
    pub(crate) sort_by: Option<String>,
    pub(crate) status: Option<String>,
    pub(crate) include_children: bool,
}

pub(crate) async fn list_all_conversations_core(
    context: &ConversationTitleContext<'_>,
    options: ListAllConversationsOptions,
) -> Result<Vec<DbConversationSummary>, AppCommandError> {
    refresh_list_titles(context).await;
    let ListAllConversationsOptions {
        folder_ids,
        agent_type,
        search,
        sort_by,
        status,
        include_children,
    } = options;
    let conversations = conversation_service::list_all(
        context.conn,
        folder_ids,
        agent_type,
        None,
        sort_by,
        status,
        include_children,
    )
    .await
    .map_err(AppCommandError::from)?;
    search::filter_conversations(context.conn, conversations, search.as_deref()).await
}

async fn refresh_list_titles(context: &ConversationTitleContext<'_>) {
    let codex_titles = match tokio::task::spawn_blocking(|| {
        CodexParser::new().load_thread_name_index()
    })
    .await
    {
        Ok(titles) => titles,
        Err(error) => {
            tracing::warn!(
                error = %error,
                "conversation list: failed to load Codex session titles; continuing without refresh"
            );
            HashMap::new()
        }
    };
    // Refresh before applying DB filters so an index title is visible on this
    // same list response. The refresh service returns only rows it changed.
    let refreshed_ids = crate::db::service::codex_title_service::refresh_codex_auto_titles(
        context.conn,
        &codex_titles,
    )
    .await;
    drop(notify_conversation_title_updates(context, refreshed_ids).await);
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn list_all_conversations(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    folder_ids: Option<Vec<i32>>,
    agent_type: Option<AgentType>,
    search: Option<String>,
    sort_by: Option<String>,
    status: Option<String>,
    include_children: Option<bool>,
) -> Result<Vec<DbConversationSummary>, AppCommandError> {
    use tauri::Manager;

    let emitter = EventEmitter::Tauri(app.clone());
    let chat_channel_manager = app.state::<crate::chat_channel::manager::ChatChannelManager>();
    let context = ConversationTitleContext {
        conn: &db.conn,
        emitter: &emitter,
        chat_channel_manager: &chat_channel_manager,
    };
    list_all_conversations_core(
        &context,
        ListAllConversationsOptions {
            folder_ids,
            agent_type,
            search,
            sort_by,
            status,
            include_children: include_children.unwrap_or(false),
        },
    )
    .await
}

pub async fn list_child_conversations_core(
    conn: &sea_orm::DatabaseConnection,
    parent_conversation_id: i32,
) -> Result<Vec<DbConversationSummary>, AppCommandError> {
    conversation_service::list_children(conn, parent_conversation_id)
        .await
        .map_err(AppCommandError::from)
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn list_child_conversations(
    db: tauri::State<'_, AppDatabase>,
    parent_conversation_id: i32,
) -> Result<Vec<DbConversationSummary>, AppCommandError> {
    list_child_conversations_core(&db.conn, parent_conversation_id).await
}

pub async fn list_opened_tabs_core(
    conn: &sea_orm::DatabaseConnection,
) -> Result<OpenedTabsSnapshot, AppCommandError> {
    // Single-transaction snapshot: reading tabs and version separately could
    // tear under a concurrent save (old tabs stamped with the new version).
    let (items, version) = tab_service::snapshot_tabs(conn)
        .await
        .map_err(AppCommandError::from)?;
    Ok(OpenedTabsSnapshot { items, version })
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn list_opened_tabs(
    db: tauri::State<'_, AppDatabase>,
) -> Result<OpenedTabsSnapshot, AppCommandError> {
    list_opened_tabs_core(&db.conn).await
}

/// Persist the open-tab set with compare-and-set on the workspace tab version,
/// then broadcast the new set on `tabs://changed` (echoing `origin` so the
/// originating client ignores its own change). A stale save (version mismatch —
/// another client committed first) is rejected without writing or emitting; the
/// caller gets `accepted: false` plus the current truth to reconcile.
pub async fn save_opened_tabs_core(
    conn: &sea_orm::DatabaseConnection,
    emitter: &EventEmitter,
    items: Vec<OpenedTab>,
    expected_version: i64,
    origin: String,
) -> Result<SaveTabsOutcome, AppCommandError> {
    let outcome = tab_service::save_all_tabs_cas(conn, items, expected_version)
        .await
        .map_err(AppCommandError::from)?;

    if outcome.accepted {
        emit_tabs_changed(emitter, outcome.version, outcome.tabs.clone(), origin);
    }

    Ok(SaveTabsOutcome {
        accepted: outcome.accepted,
        version: outcome.version,
        tabs: outcome.tabs,
    })
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn save_opened_tabs(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    items: Vec<OpenedTab>,
    expected_version: i64,
    origin: String,
) -> Result<SaveTabsOutcome, AppCommandError> {
    save_opened_tabs_core(
        &db.conn,
        &EventEmitter::Tauri(app),
        items,
        expected_version,
        origin,
    )
    .await
}

/// Synchronous implementation shared by list_conversations, list_folders, and get_stats.
fn list_conversations_sync(
    agent_type: Option<AgentType>,
    search: Option<String>,
    sort_by: Option<String>,
    folder_path: Option<String>,
) -> Vec<ConversationSummary> {
    let mut all_conversations = Vec::new();
    let mut seen_keys = HashSet::new();

    let parsers = history_parsers();

    for (at, parser) in &parsers {
        if let Some(ref filter) = agent_type {
            if filter != at {
                continue;
            }
        }
        match parser.list_conversations() {
            Ok(conversations) => {
                // Deduplicate conversations based on (agent_type, id) combination
                for conversation in conversations {
                    let key = format!("{:?}-{}", conversation.agent_type, conversation.id);
                    if seen_keys.insert(key) {
                        all_conversations.push(conversation);
                    }
                }
            }
            Err(e) => {
                tracing::error!("Error listing {} conversations: {}", at, e);
            }
        }
    }

    // Apply search filter
    if let Some(ref query) = search {
        let query_lower = query.to_lowercase();
        all_conversations.retain(|s| {
            s.title
                .as_ref()
                .map(|t| t.to_lowercase().contains(&query_lower))
                .unwrap_or(false)
                || s.folder_name
                    .as_ref()
                    .map(|p| p.to_lowercase().contains(&query_lower))
                    .unwrap_or(false)
                || s.folder_path
                    .as_ref()
                    .map(|p| p.to_lowercase().contains(&query_lower))
                    .unwrap_or(false)
                || s.git_branch
                    .as_ref()
                    .map(|b| b.to_lowercase().contains(&query_lower))
                    .unwrap_or(false)
                || s.model
                    .as_ref()
                    .map(|m| m.to_lowercase().contains(&query_lower))
                    .unwrap_or(false)
        });
    }

    // Apply folder path filter
    if let Some(ref fp) = folder_path {
        all_conversations.retain(|s| {
            s.folder_path
                .as_deref()
                .map(|p| path_eq_for_matching(p, fp.as_str()))
                .unwrap_or(false)
        });
    }

    // Apply sorting
    match sort_by.as_deref() {
        Some("oldest") => all_conversations.sort_by_key(|a| a.started_at),
        Some("messages") => {
            all_conversations.sort_by_key(|b| std::cmp::Reverse(b.message_count));
        }
        _ => all_conversations.sort_by_key(|b| std::cmp::Reverse(b.started_at)), // default: newest first
    }

    all_conversations
}

#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn list_conversations(
    agent_type: Option<AgentType>,
    search: Option<String>,
    sort_by: Option<String>,
    folder_path: Option<String>,
) -> Result<Vec<ConversationSummary>, AppCommandError> {
    tokio::task::spawn_blocking(move || {
        list_conversations_sync(agent_type, search, sort_by, folder_path)
    })
    .await
    .map_err(|e| {
        AppCommandError::task_execution_failed("Failed to list conversations")
            .with_detail(e.to_string())
    })
}

#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn get_conversation(
    agent_type: AgentType,
    conversation_id: String,
) -> Result<ConversationDetail, AppCommandError> {
    tokio::task::spawn_blocking(move || -> Result<ConversationDetail, AppCommandError> {
        let parser = parser_for_agent(agent_type);

        parser
            .get_conversation(&conversation_id)
            .map_err(parse_error_to_app_error)
    })
    .await
    .map_err(|e| {
        AppCommandError::task_execution_failed("Failed to load conversation")
            .with_detail(e.to_string())
    })?
}

#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn list_folders() -> Result<Vec<FolderInfo>, AppCommandError> {
    tokio::task::spawn_blocking(move || -> Result<Vec<FolderInfo>, AppCommandError> {
        let all_conversations = list_conversations_sync(None, None, None, None);
        Ok(compute_folders(&all_conversations))
    })
    .await
    .map_err(|e| {
        AppCommandError::task_execution_failed("Failed to list folders").with_detail(e.to_string())
    })?
}

#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn get_stats() -> Result<AgentStats, AppCommandError> {
    tokio::task::spawn_blocking(move || -> Result<AgentStats, AppCommandError> {
        let all_conversations = list_conversations_sync(None, None, None, None);
        Ok(compute_stats(&all_conversations))
    })
    .await
    .map_err(|e| {
        AppCommandError::task_execution_failed("Failed to compute conversation stats")
            .with_detail(e.to_string())
    })?
}

#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn get_sidebar_data() -> Result<SidebarData, AppCommandError> {
    tokio::task::spawn_blocking(move || -> Result<SidebarData, AppCommandError> {
        let all_conversations = list_conversations_sync(None, None, None, None);
        let folders = compute_folders(&all_conversations);
        let stats = compute_stats(&all_conversations);
        Ok(SidebarData { folders, stats })
    })
    .await
    .map_err(|e| {
        AppCommandError::task_execution_failed("Failed to build sidebar data")
            .with_detail(e.to_string())
    })?
}

fn compute_folders(all_conversations: &[ConversationSummary]) -> Vec<FolderInfo> {
    let mut folder_map: HashMap<String, FolderInfo> = HashMap::new();

    for conversation in all_conversations {
        let path = conversation
            .folder_path
            .clone()
            .unwrap_or_else(|| "unknown".to_string());
        let name = conversation
            .folder_name
            .clone()
            .unwrap_or_else(|| "unknown".to_string());

        let entry = folder_map
            .entry(path.clone())
            .or_insert_with(|| FolderInfo {
                path: path.clone(),
                name,
                agent_types: Vec::new(),
                conversation_count: 0,
            });

        entry.conversation_count += 1;
        if !entry.agent_types.contains(&conversation.agent_type) {
            entry.agent_types.push(conversation.agent_type);
        }
    }

    let mut folders: Vec<FolderInfo> = folder_map.into_values().collect();
    folders.sort_by_key(|b| std::cmp::Reverse(b.conversation_count));
    folders
}

pub async fn import_local_conversations_core(
    context: &ConversationTitleContext<'_>,
    folder_id: i32,
) -> Result<ImportResult, AppCommandError> {
    let folder = folder_service::get_folder_by_id(context.conn, folder_id)
        .await
        .map_err(AppCommandError::from)?
        .ok_or_else(|| {
            AppCommandError::not_found("Folder not found")
                .with_detail(format!("folder_id={folder_id}"))
        })?;

    let (mut result, title_candidates) =
        import_service::import_local_conversations(context.conn, folder_id, &folder.path)
            .await
            .map_err(AppCommandError::from)?;

    for candidate in title_candidates {
        let first_user_title =
            get_folder_conversation_core(context.conn, candidate.conversation_id)
                .await
                .ok()
                .and_then(|(detail, _)| first_visible_user_title(&detail.turns));
        let is_fallback = first_user_title
            .as_deref()
            .is_none_or(|title| title == candidate.title.trim());
        let refreshed = if is_fallback {
            conversation_title::refresh_fallback(
                context,
                candidate.conversation_id,
                &candidate.title,
            )
            .await
        } else {
            conversation_title::refresh_auto(context, candidate.conversation_id, &candidate.title)
                .await
        }
        .map_err(AppCommandError::from)?;
        if refreshed {
            result.updated += 1;
        } else {
            result.skipped += 1;
        }
    }

    Ok(result)
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn import_local_conversations(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    folder_id: i32,
) -> Result<ImportResult, AppCommandError> {
    use tauri::Manager;

    let chat_channel_manager = app.state::<crate::chat_channel::manager::ChatChannelManager>();
    let emitter = EventEmitter::Tauri(app.clone());
    let context = ConversationTitleContext {
        conn: &db.conn,
        emitter: &emitter,
        chat_channel_manager: &chat_channel_manager,
    };
    import_local_conversations_core(&context, folder_id).await
}

/// Build the `meta["iyw-claw.delegation"]` value for a delegation child loaded
/// from the DB. Mirrors the shape produced at runtime by
/// `acp::delegation::meta_writer::build_delegation_meta`, but only includes
/// the fields the DB can vouch for: `status` and `child_conversation_id`.
/// `child_connection_id` is omitted (no live connection for a historical
/// view; the frontend's parser treats it as optional).
///
/// Status mapping:
///  - `in_progress` → `running` (still streaming or about to)
///  - `pending_review` → `completed` (set by `TurnComplete { stop_reason:
///    "end_turn" }` — the success path; the live broker writes `completed`
///    for this same outcome, see `acp/delegation/broker.rs` Ok arm).
///  - `completed` → `completed`
///  - `cancelled` → `failed` with NO `error_code`. The DB's `Cancelled`
///    variant covers both user-cancel and turn-failure modes (refusal,
///    max_tokens, max_turn_requests, empty, unknown — see
///    `acp/lifecycle.rs` TurnComplete branch), and the broker writes a
///    distinct `error_code` per failure mode at runtime. Since the DB
///    persists only the bucket and not the specific code, we cannot
///    truthfully label the failure here — emit `failed` without a code
///    rather than mislabel non-cancel failures as `"canceled"`.
///  - other (defensive) → `running`
fn build_historical_delegation_meta(child: &DbConversationSummary) -> serde_json::Value {
    let status: &str = match child.status.as_str() {
        "in_progress" => "running",
        "pending_review" | "completed" => "completed",
        "cancelled" => "failed",
        _ => "running",
    };
    let mut obj = serde_json::Map::new();
    obj.insert("status".into(), serde_json::Value::String(status.into()));
    obj.insert(
        "child_conversation_id".into(),
        serde_json::Value::Number(child.id.into()),
    );
    serde_json::Value::Object(obj)
}

/// Walk every `delegate_to_agent` ToolUse block in `turns` and, when its
/// `tool_use_id` matches a child conversation in `children`, set
/// `meta["iyw-claw.delegation"]` to the DB-derived snapshot. Skips blocks
/// whose meta is already populated so the live-broker write (when present)
/// always wins. Tool-name match is by substring to cover the
/// MCP-prefixed (`mcp__iyw-claw-mcp__delegate_to_agent`) and bare forms
/// the host may have emitted.
fn inject_delegation_meta(turns: &mut [MessageTurn], children: &[DbConversationSummary]) {
    if children.is_empty() {
        return;
    }
    let by_parent_tool_use_id: HashMap<&str, &DbConversationSummary> = children
        .iter()
        .filter_map(|c| c.parent_tool_use_id.as_deref().map(|tu| (tu, c)))
        .collect();
    for turn in turns.iter_mut() {
        for block in turn.blocks.iter_mut() {
            if let ContentBlock::ToolUse {
                tool_use_id: Some(tu),
                tool_name,
                meta,
                ..
            } = block
            {
                if meta.is_some() {
                    continue;
                }
                if !tool_name.contains("delegate_to_agent") {
                    continue;
                }
                if let Some(child) = by_parent_tool_use_id.get(tu.as_str()) {
                    *meta = Some(serde_json::json!({
                        "iyw-claw.delegation": build_historical_delegation_meta(child),
                    }));
                }
            }
        }
    }
}

/// Core logic for loading a folder conversation with full OpenClaw fallback.
/// Shared by both the Tauri command and the web handler.
///
/// Returns the detail plus the title parsed from the session file this call
/// just read (`None` when no file matched). The live wrapper uses that title to
/// backfill the DB row's title when the user hasn't locked it — reusing this
/// already-happening per-turn parse rather than reading the file again.
pub async fn get_folder_conversation_core(
    conn: &sea_orm::DatabaseConnection,
    conversation_id: i32,
) -> Result<(DbConversationDetail, Option<String>), AppCommandError> {
    let summary = super::history_read::read(conn, conversation_id, || {
        conversation_service::get_by_id(conn, conversation_id)
    })
        .await
        .map_err(AppCommandError::from)?;
    let segment_specs =
        super::history_read::read(conn, conversation_id, || {
            conversation_session_segment_service::visible_history(conn, &summary)
        })
            .await
            .map_err(AppCommandError::from)?
            .into_iter()
            .filter_map(|segment| {
                segment.external_id.map(|external_id| {
                    (
                        segment.id,
                        external_id,
                        segment.status == conversation_session_segment_service::STATUS_ACTIVE,
                    )
                })
            })
            .collect::<Vec<_>>();

    let (mut turns, session_stats, resolved_ext_id, mut parsed_title, transcript_watermark) =
        if segment_specs.len() > 1 {
            let agent_type = summary.agent_type;
            tokio::task::spawn_blocking(move || {
                load_segmented_conversation(agent_type, segment_specs)
            })
            .await
            .map_err(|error| {
                AppCommandError::task_execution_failed(
                    "Failed to read conversation segment history",
                )
                .with_detail(error.to_string())
            })??
        } else if let Some(ref ext_id) = summary.external_id {
            let at = summary.agent_type;
            let eid = ext_id.clone();
            let db_created_at = summary.created_at;
            let folder_path_for_fallback = {
                let folder = folder_service::get_folder_by_id(conn, summary.folder_id)
                    .await
                    .ok()
                    .flatten();
                folder.map(|f| f.path)
            };
            tokio::task::spawn_blocking(move || -> Result<_, AppCommandError> {
                let parser = parser_for_agent(at);
                match parser.get_conversation(&eid) {
                    Ok(d) => Ok((
                        d.turns,
                        d.session_stats,
                        None,
                        d.summary.title,
                        d.transcript_watermark,
                    )),
                    Err(crate::parsers::ParseError::ConversationNotFound(_)) => {
                        // The external_id may no longer match any local file —
                        // e.g. an ACP session UUID (OpenClaw, Cline) or a stale
                        // ID after session/new fallback overwrote the original
                        // (Gemini CLI).  Fall back to matching by folder_path
                        // and started_at from the parsed conversation list.
                        if matches!(
                            at,
                            AgentType::OpenClaw | AgentType::Cline | AgentType::Gemini
                        ) {
                            if let Ok(all) = parser.list_conversations() {
                                // Filter by folder_path first, then find the closest
                                // started_at match within 300 seconds of db_created_at.
                                let matched = all
                                    .into_iter()
                                    .filter(|c| {
                                        c.folder_path
                                            .as_ref()
                                            .zip(folder_path_for_fallback.as_ref())
                                            .is_some_and(|(a, b)| path_eq_for_matching(a, b))
                                    })
                                    .min_by_key(|c| {
                                        (c.started_at - db_created_at).num_seconds().unsigned_abs()
                                    })
                                    .filter(|c| {
                                        let diff = (c.started_at - db_created_at)
                                            .num_seconds()
                                            .unsigned_abs();
                                        diff < 300
                                    });
                                if let Some(conv) = matched {
                                    let new_ext_id = conv.id.clone();
                                    if let Ok(d) = parser.get_conversation(&new_ext_id) {
                                        return Ok((
                                            d.turns,
                                            d.session_stats,
                                            Some(new_ext_id),
                                            d.summary.title,
                                            d.transcript_watermark,
                                        ));
                                    }
                                }
                            }
                        }
                        Ok((vec![], None, None, None, None))
                    }
                    Err(e) => Err(parse_error_to_app_error(e)),
                }
            })
            .await
            .map_err(|e| {
                AppCommandError::task_execution_failed(
                    "Failed to read conversation turns from session file",
                )
                .with_detail(e.to_string())
            })??
        } else {
            (vec![], None, None, None, None)
        };

    strip_private_user_context(&mut turns);
    if summary.agent_type == AgentType::ClaudeCode {
        prompt_receipts::merge(conn, conversation_id, &mut turns).await?;
    }
    parsed_title = parsed_title
        .map(|title| crate::user_memory::strip_user_context(&title))
        .filter(|title| !crate::acp::conversation_title_summary::is_private_title_candidate(title));
    if parsed_title
        .as_deref()
        .is_none_or(|title| title.trim().is_empty())
    {
        parsed_title = first_visible_user_title(&turns);
    }

    // If we resolved a different external_id (e.g. ACP UUID → parser branch ID),
    // update the database so future lookups are direct.
    if let Some(new_ext_id) = resolved_ext_id {
        let _ = conversation_service::update_external_id(conn, conversation_id, new_ext_id).await;
    }

    let mut summary = summary;
    summary.message_count = turns.len() as u32;

    // Historical recovery for the read-only sub-agent viewer: JSONL parsers
    // don't carry `meta["iyw-claw.delegation"]`, so a reloaded conversation
    // can't drive the parent UI's child-conversation lookup. Join on
    // `parent_id = summary.id` to repopulate it from the DB. Failure to
    // fetch children silently degrades to "no button on the card" (the
    // pre-fix behavior), never to a failed detail load.
    let children = conversation_service::list_children(conn, conversation_id)
        .await
        .unwrap_or_default();
    inject_delegation_meta(&mut turns, &children);
    crate::acp::plugin_app_events::inject_history_meta(conn, conversation_id, &mut turns).await;

    Ok((
        DbConversationDetail {
            backend_consumption: None,
            summary,
            turns,
            session_stats,
            transcript_watermark,
            in_flight_user_turn_id: None,
            history_total_turns: 0,
            history_start: 0,
            history_assistant_turns_before: 0,
            history_stale: false,
        },
        parsed_title,
    ))
}

fn load_segmented_conversation(
    agent_type: AgentType,
    segments: Vec<(i32, String, bool)>,
) -> Result<
    (
        Vec<MessageTurn>,
        Option<SessionStats>,
        Option<String>,
        Option<String>,
        Option<u64>,
    ),
    AppCommandError,
> {
    let parser = parser_for_agent(agent_type);
    let mut turns = Vec::new();
    let mut seen = HashSet::new();
    let mut stats = None;
    let mut title = None;
    let mut watermark = None;
    for (segment_id, external_id, active) in segments {
        let detail = match parser.get_conversation(&external_id) {
            Ok(detail) => detail,
            Err(crate::parsers::ParseError::ConversationNotFound(_)) if !active => {
                tracing::warn!(
                    segment_id,
                    external_id,
                    "[conversation-history] closed session segment transcript is unavailable"
                );
                continue;
            }
            Err(error) => return Err(parse_error_to_app_error(error)),
        };
        for turn in detail.turns {
            if seen.insert((segment_id, turn.id.clone())) {
                turns.push(turn);
            }
        }
        stats = detail.session_stats.or(stats);
        title = detail.summary.title.or(title);
        watermark = detail.transcript_watermark.or(watermark);
    }
    Ok((turns, stats, None, title, watermark))
}

fn strip_private_user_context(turns: &mut Vec<MessageTurn>) {
    for turn in turns.iter_mut() {
        turn.blocks.retain_mut(|block| match block {
            ContentBlock::Text { text } if matches!(turn.role, TurnRole::User) => {
                *text = crate::user_memory::strip_user_context(text);
                !text.is_empty()
                    && !crate::acp::conversation_title_summary::is_private_user_context(text)
            }
            ContentBlock::Text { text } if matches!(turn.role, TurnRole::Assistant) => {
                *text = crate::user_memory::strip_agent_lessons(text);
                !text.is_empty()
            }
            _ => true,
        });
    }
    turns.retain(|turn| {
        !matches!(turn.role, TurnRole::User | TurnRole::Assistant) || !turn.blocks.is_empty()
    });
}

fn first_visible_user_title(turns: &[MessageTurn]) -> Option<String> {
    turns
        .iter()
        .filter(|turn| matches!(turn.role, TurnRole::User))
        .find_map(|turn| {
            let text = turn
                .blocks
                .iter()
                .filter_map(|block| match block {
                    ContentBlock::Text { text } => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            let title = crate::parsers::title_from_user_text(&text);
            (!title.is_empty()).then_some(title)
        })
}

/// A normalized, comparable view of a user turn's renderable content. Used to
/// match the live in-flight prompt (`UserMessageBlock`s) against a parser-built
/// user turn (`ContentBlock`s), whose two id namespaces never line up. Mirrors
/// the frontend `userTurnContentKey`: only text and image carry identity, text
/// is compared verbatim, images by `(mime_type, data)`, and block order is
/// preserved so a rearrangement of the same pieces is not a match.
#[derive(PartialEq)]
enum UserContentSig {
    Text(String),
    Image { mime_type: String, data: String, uri: Option<String> },
}

fn sig_from_user_message_blocks(
    blocks: &[crate::acp::types::UserMessageBlock],
) -> Vec<UserContentSig> {
    blocks
        .iter()
        .map(|b| match b {
            crate::acp::types::UserMessageBlock::Text { text } => {
                UserContentSig::Text(text.clone())
            }
            crate::acp::types::UserMessageBlock::Image {
                data, mime_type, uri,
            } => UserContentSig::Image {
                mime_type: if data.is_empty() && uri.is_some() { String::new() } else { mime_type.clone() },
                data: data.clone(),
                uri: data.is_empty().then(|| uri.clone()).flatten(),
            },
        })
        .collect()
}

/// `Some(sig)` only for a plain user prompt (text/image blocks). Any other block
/// type means this isn't a prompt we can match by content, so we return `None`
/// and the caller leaves the turn untouched.
fn sig_from_turn_blocks(blocks: &[ContentBlock]) -> Option<Vec<UserContentSig>> {
    let mut sig = Vec::with_capacity(blocks.len());
    for b in blocks {
        match b {
            ContentBlock::Text { text } => sig.push(UserContentSig::Text(text.clone())),
            ContentBlock::Image {
                data, mime_type, uri,
            } => sig.push(UserContentSig::Image {
                mime_type: if data.is_empty() && uri.is_some() { String::new() } else { mime_type.clone() },
                data: data.clone(),
                uri: data.is_empty().then(|| uri.clone()).flatten(),
            }),
            _ => return None,
        }
    }
    Some(sig)
}

/// Stamp the persisted in-flight user turn with the broadcast `message_id`.
///
/// A cross-client viewer renders the in-flight prompt from two sources that use
/// different ids: the live broadcast/snapshot keys it by `pending.message_id`,
/// while the reloaded transcript carries the same prompt under a parser-assigned
/// `turn-N` id. Rewriting the persisted turn's id to the broadcast id lets the
/// frontend's id-dedup collapse the two into one instead of showing the prompt
/// twice.
///
/// The in-flight prompt is located tail-bounded:
///   - the trailing user turn (Claude/Codex write the assistant turn only on
///     completion, so mid-stream the transcript ends exactly at the prompt); or
///   - the user turn immediately before a *single* trailing assistant turn
///     (OpenCode and Gemini persist a partial assistant turn mid-stream, so the
///     transcript tail is `[.., user X, partial assistant Y]`).
///
/// A recency check then disambiguates: the in-flight prompt was persisted by the
/// agent CLI at/after `started_at` (the agent — a local subprocess sharing this
/// machine's clock — writes the prompt on receiving it), whereas a *prior*
/// identical prompt was persisted during an earlier turn and so predates
/// `started_at`. Without it, a repeated identical prompt whose tail is
/// `[user X, COMPLETED assistant]` (the new copy not yet persisted) would be
/// mistaken for the in-flight prompt and stamped, which — combined with the
/// frontend's keep-first user dedup — would HIDE the genuinely new prompt.
/// Neither agent exposes a per-turn "still streaming" flag in its transcript
/// (OpenCode falls back to the creation timestamp and folds completed tool
/// rows; Gemini always stamps a completion time), so this wall-clock recency is
/// the reliable signal. `started_at` is captured when the backend broadcasts the
/// `UserMessage` event — strictly before the agent request is issued — so the
/// in-flight prompt is always persisted at/after it and no backward tolerance is
/// needed; allowing one would risk mis-stamping a fast prior identical prompt
/// and hiding the new one.
///
/// The match also requires identical content, so an unrelated prompt is never
/// stamped; on no match the turns are left untouched and the viewer keeps
/// showing its synthesized copy — a recoverable transient duplicate, never a
/// hidden prompt. When `started_at` is unknown the recency check can't run, so
/// nothing is stamped (the safe, keep-visible default).
///
/// Returns the stamped turn's (new) id when a stamp is applied, so the caller can
/// surface it on the detail response as `in_flight_user_turn_id`. The frontend
/// uses that to locate the in-flight prompt and, while the live reply is in hand,
/// hide the partial assistant turn OpenCode/Gemini persist after it mid-stream
/// (which would otherwise double-render against the live reply). Returning the id
/// rather than truncating here is deliberate: removing the partial server-side
/// could hide a *completed* reply in the end-of-turn race (the agent may persist
/// the final assistant row before the backend processes `TurnComplete` and clears
/// the live state, after which an attaching client's snapshot can't recover it).
fn apply_in_flight_message_id(
    turns: &mut [MessageTurn],
    pending: &crate::acp::session_state::PendingUserMessage,
    started_at: Option<chrono::DateTime<chrono::Utc>>,
) -> Option<String> {
    let started_at = started_at?;
    // Recency gate. `started_at` is recorded when the backend broadcasts the
    // `UserMessage` event, which happens *before* the agent request is issued
    // (see `connection.rs`), so the agent — a local subprocess on this machine's
    // clock — necessarily persists the in-flight prompt at a wall-clock instant
    // at or after `started_at`. A *prior* identical prompt was persisted during
    // an earlier turn and is therefore strictly older. We allow no backward
    // tolerance: any window before `started_at` could admit a fast prior
    // identical prompt (a turn can complete and be re-sent in well under a
    // second), and stamping it would HIDE the genuinely new prompt via the
    // frontend's keep-first user dedup. Erring the other way only ever yields a
    // recoverable visible duplicate, so the strict bound is the safe one.
    let want = sig_from_user_message_blocks(&pending.blocks);
    // 追加输入会让起始请求离开尾部，仍按本轮时间和正文定位首个匹配。
    let target_idx = turns.iter().position(|turn| {
        matches!(turn.role, TurnRole::User)
            && turn.timestamp >= started_at
            && sig_from_turn_blocks(&turn.blocks).as_ref() == Some(&want)
    })?;
    // 时间线按 ID 去重，不能覆盖成已存在的其他消息 ID。
    let collides = turns
        .iter()
        .enumerate()
        .any(|(i, t)| i != target_idx && t.id == pending.message_id);
    if collides {
        return None;
    }
    turns[target_idx].id = pending.message_id.clone();
    Some(pending.message_id.clone())
}

/// `get_folder_conversation_core` plus live in-flight correlation: when a turn is
/// currently running on the conversation's connection, stamp the persisted
/// in-flight user turn with the broadcast `message_id` so a cross-client viewer
/// dedups it against its synthesized copy, and report that turn's id on the detail
/// as `in_flight_user_turn_id` so the frontend can hide the partial assistant
/// reply persisted after it mid-stream. A no-op (one cheap lock pass) when no turn
/// is in flight. Shared by the Tauri command and the web handler.
pub async fn get_folder_conversation_with_live_core(
    conn: &sea_orm::DatabaseConnection,
    manager: &crate::acp::manager::ConnectionManager,
    chat_channel_manager: &crate::chat_channel::manager::ChatChannelManager,
    emitter: &EventEmitter,
    conversation_id: i32,
) -> Result<DbConversationDetail, AppCommandError> {
    let (mut detail, parsed_title) = get_folder_conversation_core(conn, conversation_id).await?;

    // Per-turn auto-title backfill. The parse `get_folder_conversation_core`
    // just did already produced the session-file title; adopt it (and broadcast
    // a sidebar upsert) whenever the user hasn't renamed this conversation by
    // hand. The source-aware title write re-checks lock, priority, and equality,
    // so once the title converges this becomes a cheap no-op.
    if !detail.summary.title_locked {
        if let Some(parsed) = parsed_title.as_deref().map(str::trim) {
            if !parsed.is_empty()
                && (detail.summary.title.as_deref() != Some(parsed)
                    || detail.summary.title_source
                        == crate::db::entities::conversation::ConversationTitleSource::UserFallback)
            {
                let title_context = ConversationTitleContext {
                    conn,
                    emitter,
                    chat_channel_manager,
                };
                let fallback = first_visible_user_title(&detail.turns);
                let is_fallback = fallback.as_deref() == Some(parsed);
                let refresh = if is_fallback {
                    conversation_title::refresh_fallback(&title_context, conversation_id, parsed)
                        .await
                } else {
                    conversation_title::refresh_auto(&title_context, conversation_id, parsed).await
                };
                match refresh {
                    Ok(true) => {
                        detail.summary.title = Some(parsed.to_string());
                        detail.summary.title_source = if is_fallback {
                            crate::db::entities::conversation::ConversationTitleSource::UserFallback
                        } else {
                            crate::db::entities::conversation::ConversationTitleSource::Agent
                        };
                        tracing::info!(
                            conversation_id,
                            is_fallback,
                            "[conversation-title] parsed title refreshed"
                        );
                    }
                    Ok(false) => {}
                    Err(e) => tracing::error!(
                        "[conversations] auto-title refresh failed for {conversation_id}: {e}"
                    ),
                }
            }
        }
    }

    if let Some((pending, started_at)) = manager
        .pending_user_message_for_conversation(conversation_id)
        .await
    {
        detail.in_flight_user_turn_id =
            apply_in_flight_message_id(&mut detail.turns, &pending, started_at);
    }
    crate::acp::turn_timing::enrich(conn, manager, &mut detail).await?;
    Ok(detail)
}

pub async fn get_folder_conversation_page_core(
    conn: &sea_orm::DatabaseConnection,
    manager: &crate::acp::manager::ConnectionManager,
    chat_channel_manager: &crate::chat_channel::manager::ChatChannelManager,
    emitter: &EventEmitter,
    conversation_id: i32,
    before: Option<usize>,
    force_refresh: bool,
) -> Result<DbConversationDetail, AppCommandError> {
    let started_at = std::time::Instant::now();
    let summary = super::history_read::read(conn, conversation_id, || {
        conversation_service::get_by_id(conn, conversation_id)
    })
        .await
        .map_err(AppCommandError::from)?;
    let cache_revision = crate::commands::conversation_history_cache::revision(
        summary.external_id.as_deref(),
        summary.updated_at,
    );
    let cached = if force_refresh {
        None
    } else {
        let revision = cache_revision.clone();
        tokio::task::spawn_blocking(move || {
            crate::commands::conversation_history_cache::load(conversation_id, &revision, before)
        })
        .await
        .map_err(|error| AppCommandError::task_execution_failed(error.to_string()))?
    };
    let cache_lookup_ms = started_at.elapsed().as_millis();
    let cache_fresh = cached.as_ref().map(|(_, fresh)| *fresh);
    let mut detail = if let Some((cached, fresh)) = cached {
        let mut cached = cached;
        // 后端消费按当前登录身份核对，历史缓存不跨登录复用确认结果。
        cached.backend_consumption = None;
        super::conversation_points::enrich_cached(conn, &mut cached).await;
        // 更早正文不因缺少账单而失效，尾页继续负责当前身份的消费核对。
        let points_missing = before.is_none() && super::conversation_points::missing(&cached);
        cached.history_stale = !fresh || points_missing;
        cached
    } else {
        let mut parsed = get_folder_conversation_with_live_core(
            conn,
            manager,
            chat_channel_manager,
            emitter,
            conversation_id,
        )
        .await?;
        if force_refresh && before.is_none() {
            super::conversation_points::enrich(conn, &mut parsed).await;
        } else {
            super::conversation_points::enrich_cached(conn, &mut parsed).await;
        }
        tracing::info!(
            conversation_id,
            before,
            force_refresh,
            turns = parsed.turns.len(),
            elapsed_ms = started_at.elapsed().as_millis(),
            "[conversation-history] transcript parsed"
        );
        let mut page = crate::commands::conversation_history_cache::page(&parsed, before);
        page.history_stale = !force_refresh
            && before.is_none()
            && super::conversation_points::missing(&parsed);
        crate::commands::conversation_history_cache::schedule(
            conversation_id,
            cache_revision,
            parsed,
        );
        return Ok(page);
    };
    detail.history_stale = detail.history_stale && !force_refresh;
    crate::acp::turn_timing::enrich(conn, manager, &mut detail).await?;
    tracing::info!(
        conversation_id,
        before,
        fresh = cache_fresh,
        start = detail.history_start,
        turns = detail.turns.len(),
        cache_lookup_ms,
        elapsed_ms = started_at.elapsed().as_millis(),
        "[conversation-history] cache hit"
    );
    Ok(detail)
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn get_folder_conversation(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    manager: tauri::State<'_, crate::acp::manager::ConnectionManager>,
    chat_channel_manager: tauri::State<'_, crate::chat_channel::manager::ChatChannelManager>,
    conversation_id: i32,
    before: Option<usize>,
    force_refresh: Option<bool>,
) -> Result<DbConversationDetail, AppCommandError> {
    get_folder_conversation_page_core(
        &db.conn,
        &manager,
        &chat_channel_manager,
        &EventEmitter::Tauri(app),
        conversation_id,
        before,
        force_refresh.unwrap_or(false),
    )
    .await
    .inspect_err(|error| {
        let pool = db.conn.get_sqlite_connection_pool();
        tracing::warn!(
            conversation_id,
            pool_size = pool.size(),
            pool_idle = pool.num_idle(),
            code = ?error.code,
            error = %error.message,
            detail = ?error.detail,
            "[conversation-history] detail request failed"
        );
    })
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn get_conversation_verifications(
    db: tauri::State<'_, AppDatabase>, conversation_id: i32,
) -> Result<Vec<serde_json::Value>, AppCommandError> {
    Ok(crate::acp::side_transcript::verifications(&db.conn, conversation_id).await?)
}

pub struct ContextPrimerSource<'a> {
    pub conn: &'a sea_orm::DatabaseConnection,
    pub manager: &'a crate::acp::manager::ConnectionManager,
    pub chat_channel_manager: &'a crate::chat_channel::manager::ChatChannelManager,
    pub emitter: &'a EventEmitter,
}

pub async fn get_conversation_context_primer_core(
    source: ContextPrimerSource<'_>,
    conversation_id: i32,
) -> Result<ConversationContextPrimer, AppCommandError> {
    build_conversation_context_primer(source, conversation_id, false).await
}

pub async fn get_conversation_continuation_primer_core(
    source: ContextPrimerSource<'_>,
    conversation_id: i32,
) -> Result<ConversationContextPrimer, AppCommandError> {
    build_conversation_context_primer(source, conversation_id, true).await
}

async fn build_conversation_context_primer(
    source: ContextPrimerSource<'_>,
    conversation_id: i32,
    for_continuation: bool,
) -> Result<ConversationContextPrimer, AppCommandError> {
    let started_at = std::time::Instant::now();
    let detail = get_folder_conversation_page_core(
        source.conn,
        source.manager,
        source.chat_channel_manager,
        source.emitter,
        conversation_id,
        None,
        false,
    )
    .await?;
    let mut turns = detail.turns;
    if let Some(in_flight_id) = detail.in_flight_user_turn_id.as_deref() {
        if let Some(index) = turns.iter().position(|turn| turn.id == in_flight_id) {
            turns.truncate(index);
        }
    }
    let primer = if for_continuation {
        build_continuation_context_primer(&turns)
    } else {
        build_context_primer(&turns)
    };
    tracing::info!(
        conversation_id,
        visible_turns = turns.len(),
        included_user_turns = primer.included_user_turns,
        total_user_turns = primer.total_user_turns,
        primer_chars = primer.text.chars().count(),
        truncated = primer.truncated,
        for_continuation,
        elapsed_ms = started_at.elapsed().as_millis(),
        "[conversation-context-primer] generated"
    );
    Ok(primer)
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn get_conversation_context_primer(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    manager: tauri::State<'_, crate::acp::manager::ConnectionManager>,
    chat_channel_manager: tauri::State<'_, crate::chat_channel::manager::ChatChannelManager>,
    conversation_id: i32,
) -> Result<ConversationContextPrimer, AppCommandError> {
    get_conversation_context_primer_core(
        ContextPrimerSource {
            conn: &db.conn,
            manager: &manager,
            chat_channel_manager: &chat_channel_manager,
            emitter: &EventEmitter::Tauri(app),
        },
        conversation_id,
    )
    .await
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn get_conversation_continuation_primer(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    manager: tauri::State<'_, crate::acp::manager::ConnectionManager>,
    chat_channel_manager: tauri::State<'_, crate::chat_channel::manager::ChatChannelManager>,
    conversation_id: i32,
) -> Result<ConversationContextPrimer, AppCommandError> {
    get_conversation_continuation_primer_core(
        ContextPrimerSource {
            conn: &db.conn,
            manager: &manager,
            chat_channel_manager: &chat_channel_manager,
            emitter: &EventEmitter::Tauri(app),
        },
        conversation_id,
    )
    .await
}

/// Emit a `conversation://changed` Upsert for `conversation_id` so every
/// client's sidebar inserts-or-replaces the row in real time. Re-fetches the
/// fresh summary via `get_by_id`, which filters out soft-deleted rows — so an
/// upsert racing a delete is silently dropped (no row resurrection).
/// Best-effort: the DB write already succeeded; on fetch failure clients
/// reconcile on the next refresh / WS reconnect.
///
/// Lives at the wrapper layer (not inside the `_core` fns) so the many
/// internal/test callers of `create_conversation_core` don't fire sidebar
/// events, and so `_core` stays a pure DB primitive.
pub(crate) async fn emit_conversation_upsert(
    emitter: &EventEmitter,
    conn: &sea_orm::DatabaseConnection,
    conversation_id: i32,
) {
    // Automation run conversations are intentionally private to the
    // automation detail view. The run-history link can still load them by id,
    // while ordinary sidebar clients never receive an upsert for the row.
    if automation_run::Entity::find()
        .filter(automation_run::Column::ConversationId.eq(conversation_id))
        .one(conn)
        .await
        .ok()
        .flatten()
        .is_some()
    {
        return;
    }
    match conversation_service::get_by_id(conn, conversation_id).await {
        Ok(summary) => {
            if summary.kind == conversation::ConversationKind::BotGroup {
                return;
            }
            // Broadcast EVERY conversation, root or delegation child. The
            // sidebar's root list still drops children (the frontend keeps
            // `parent_id != null` out of its root array via `applyConversationUpsert`);
            // a separate subscriber routes child upserts into the expanded
            // sub-session subtree by `parent_id`. The summary carries `parent_id`
            // (serialized for children only) and a fresh `child_count`, so a
            // newly-spawned child can appear live and bump its parent's chevron.
            emit_event(
                emitter,
                CONVERSATION_CHANGED_EVENT,
                ConversationChange::Upsert {
                    summary: Box::new(summary),
                },
            )
        }
        Err(e) => tracing::warn!(
            "[conversations] upsert emit skipped (get_by_id {conversation_id} failed): {e}"
        ),
    }
}

/// Emit a `conversation://changed` Deleted for `conversation_id` so every
/// client removes the row. No re-fetch: the row is already soft-deleted.
pub(crate) fn emit_conversation_deleted(emitter: &EventEmitter, conversation_id: i32) {
    emit_event(
        emitter,
        CONVERSATION_CHANGED_EVENT,
        ConversationChange::Deleted {
            id: conversation_id,
        },
    );
}

/// Broadcast a `tabs://changed` snapshot so every client converges its open-tab
/// set. `origin` is the originating client's id (echoed so it can ignore its own
/// change) or the sentinel `"server"` for cascade-originated changes that every
/// client applies.
pub(crate) fn emit_tabs_changed(
    emitter: &EventEmitter,
    version: i64,
    tabs: Vec<OpenedTab>,
    origin: String,
) {
    emit_event(
        emitter,
        TABS_CHANGED_EVENT,
        TabsChanged {
            version,
            origin,
            tabs,
        },
    );
}

/// Invalidate any open tabs pointing at a just-deleted conversation. Conversation
/// deletion is a SOFT delete, so the FK CASCADE never removes the tab row — we do
/// it explicitly. The tab version is ALWAYS advanced as a barrier (so a
/// concurrent stale save can't re-add a tab for the deleted conversation), but we
/// only broadcast when a persisted tab actually changed — a zero-row deletion
/// needs no broadcast (an in-flight saver reconciles via its rejected CAS). Lives
/// at the wrapper layer (not in `delete_conversation_core`) so internal/test
/// callers don't fire tab events.
pub(crate) async fn cleanup_tabs_for_deleted_conversation(
    emitter: &EventEmitter,
    conn: &sea_orm::DatabaseConnection,
    conversation_id: i32,
) {
    match tab_service::delete_conversation_tabs_and_bump(conn, conversation_id).await {
        Ok(inv) => {
            if let Some(tabs) = inv.emit {
                emit_tabs_changed(emitter, inv.version, tabs, "server".to_string());
            }
        }
        Err(e) => tracing::error!(
            "[conversations] tab cleanup failed (delete tabs for conversation {conversation_id}): {e}"
        ),
    }
}

/// Core logic for creating a conversation with git branch detection.
/// Shared by both the Tauri command and the web handler.
pub async fn create_conversation_core(
    conn: &sea_orm::DatabaseConnection,
    folder_id: i32,
    agent_type: AgentType,
    title: Option<String>,
) -> Result<i32, AppCommandError> {
    let git_branch = detect_conversation_branch(conn, folder_id).await?;
    let model = conversation_service::create(conn, folder_id, agent_type, title, git_branch)
        .await
        .map_err(AppCommandError::from)?;
    Ok(model.id)
}

pub async fn create_automation_conversation_core(
    conn: &sea_orm::DatabaseConnection,
    run_id: i32,
    folder_id: i32,
    agent_type: AgentType,
    title: Option<String>,
    connection_id: String,
    worktree_folder_id: Option<i32>,
) -> Result<i32, AppCommandError> {
    use sea_orm::TransactionTrait;

    let git_branch = detect_conversation_branch(conn, folder_id).await?;
    let txn = conn
        .begin()
        .await
        .map_err(|error| AppCommandError::from(DbError::Database(error)))?;
    let model = conversation_service::create(&txn, folder_id, agent_type, title, git_branch)
        .await
        .map_err(AppCommandError::from)?;
    crate::db::service::automation_service::attach_run_runtime(
        &txn,
        run_id,
        Some(model.id),
        Some(connection_id),
        worktree_folder_id,
    )
    .await
    .map_err(AppCommandError::from)?;
    txn.commit()
        .await
        .map_err(|error| AppCommandError::from(DbError::Database(error)))?;
    Ok(model.id)
}

async fn detect_conversation_branch(
    conn: &sea_orm::DatabaseConnection,
    folder_id: i32,
) -> Result<Option<String>, AppCommandError> {
    let folder = folder_service::get_folder_by_id(conn, folder_id)
        .await
        .map_err(AppCommandError::from)?;
    Ok(match folder {
        Some(folder) => detect_git_branch(&folder.path).await,
        None => None,
    })
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn create_conversation(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    folder_id: i32,
    agent_type: AgentType,
    title: Option<String>,
) -> Result<i32, AppCommandError> {
    let id = create_conversation_core(&db.conn, folder_id, agent_type, title).await?;
    emit_conversation_upsert(&EventEmitter::Tauri(app), &db.conn, id).await;
    Ok(id)
}

/// Result of [`create_chat_conversation_core`]: the new conversation id plus the
/// hidden chat folder backing it, so the frontend can drop the folder straight
/// into `allFolders` (resolving cwd / active-folder) without a refetch.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateChatConversationResult {
    pub conversation_id: i32,
    pub folder_id: i32,
    pub folder: FolderDetail,
}

/// Result of [`create_chat_dir`]: the freshly created scratch directory path.
/// Handed to the frontend so a chat draft can point its ACP connection at a real
/// cwd *before* any conversation row exists.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateChatDirResult {
    pub path: String,
}

/// Create a fresh dated scratch directory for a chat-mode conversation and
/// return its absolute path. Mirrors Codex's date-grouped session dirs:
/// `<data_dir>/chat-sessions/<YYYY-MM-DD>/<uuid>/`.
///
/// This is a pure filesystem operation — it writes NO database rows — so it can
/// run eagerly the moment the user picks "no-folder mode" (giving the ACP
/// connection a cwd to spawn in) without breaching the lazy-conversation
/// invariant. The row-creating [`create_chat_conversation_core`] later reuses
/// this directory via its `existing_dir` parameter, so the connection's cwd
/// never moves across the first send.
pub fn create_chat_dir_core(data_dir: &std::path::Path) -> Result<String, AppCommandError> {
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    let unique = uuid::Uuid::new_v4().simple().to_string();
    let dir = data_dir.join("chat-sessions").join(date).join(unique);
    std::fs::create_dir_all(&dir).map_err(AppCommandError::io)?;
    Ok(dir.to_string_lossy().to_string())
}

/// How long a scratch dir must have sat untouched before the GC may reclaim it.
/// Spares a directory that an in-flight chat draft in another window just minted
/// (it has no conversation row yet, so it would otherwise look orphaned).
const CHAT_SCRATCH_STALE: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// Layout-invariant key for a chat scratch dir: its trailing `(<date>, <uuid>)`
/// path components. The GC matches live dirs by this tail rather than the full
/// path string, so a different *spelling* of the same data_dir (e.g. a symlinked
/// vs canonical `IYW_CLAW_DATA_DIR` naming the same storage) still matches — a live
/// dir must never be misclassified as an orphan and deleted. `<uuid>` is a v4
/// UUID (globally unique), so the tail is collision-free in practice. Returns
/// `None` if the path lacks a leaf or parent component.
fn chat_dir_key(path: &std::path::Path) -> Option<(String, String)> {
    let uuid = path.file_name()?.to_string_lossy().to_string();
    let date = path.parent()?.file_name()?.to_string_lossy().to_string();
    Some((date, uuid))
}

/// Reclaim orphaned chat scratch directories under
/// `<data_dir>/chat-sessions/<date>/<uuid>/`. A chat draft eagerly mints a
/// scratch dir (see [`create_chat_dir_core`]) the moment "no-folder mode" is
/// picked, *before* any DB row exists; quitting before the first send — or
/// deleting a chat conversation, which intentionally leaves the dir on disk —
/// orphans it forever. This startup sweep removes the leak.
///
/// A `<uuid>` dir is reclaimed iff it is NOT bound to a live chat folder AND it
/// is older than [`CHAT_SCRATCH_STALE`]. "Live" excludes both pre-send drafts
/// (no row) and post-delete dirs (soft-deleted row), so both are reclaimed while
/// bound chats are spared. Returns the number of `<uuid>` dirs removed. Never
/// fatal: every filesystem error is logged and skipped.
pub async fn gc_orphan_chat_dirs_core(
    conn: &sea_orm::DatabaseConnection,
    data_dir: &std::path::Path,
) -> Result<usize, AppCommandError> {
    gc_orphan_chat_dirs_core_with_threshold(conn, data_dir, CHAT_SCRATCH_STALE).await
}

/// [`gc_orphan_chat_dirs_core`] with the staleness threshold injected, for tests.
/// A zero `stale` forces every dir to count as stale (deterministic, independent
/// of clock/mtime resolution); the production entry point always passes
/// [`CHAT_SCRATCH_STALE`].
pub(crate) async fn gc_orphan_chat_dirs_core_with_threshold(
    conn: &sea_orm::DatabaseConnection,
    data_dir: &std::path::Path,
    stale: std::time::Duration,
) -> Result<usize, AppCommandError> {
    let root = data_dir.join("chat-sessions");
    if !root.is_dir() {
        return Ok(0);
    }

    // Dirs bound to a live chat conversation, keyed by their layout-invariant
    // `(<date>, <uuid>)` tail (see `chat_dir_key`) rather than the full path
    // string. This survives a data_dir spelled differently across runs (e.g. a
    // symlinked vs canonical `IYW_CLAW_DATA_DIR` pointing at the same storage),
    // which a full-string compare would miss — misclassifying the live dir as an
    // orphan and deleting it. We deliberately do NOT canonicalize (it fails on
    // missing paths and could itself alias two distinct dirs); keying by the tail
    // makes the worst case a missed deletion (a leak), never data loss.
    let live: HashSet<(String, String)> = folder_service::list_live_chat_folder_paths(conn)
        .await
        .map_err(AppCommandError::from)?
        .iter()
        .filter_map(|p| chat_dir_key(std::path::Path::new(p)))
        .collect();

    let now = std::time::SystemTime::now();
    let mut removed = 0usize;

    let date_dirs = match std::fs::read_dir(&root) {
        Ok(rd) => rd,
        Err(err) => {
            tracing::error!(
                "[conversations] chat-dir GC: read {} failed: {err}",
                root.display()
            );
            return Ok(0);
        }
    };

    for date_entry in date_dirs.filter_map(Result::ok) {
        let date_path = date_entry.path();
        if !date_path.is_dir() {
            continue;
        }
        let date_key = match date_path.file_name() {
            Some(name) => name.to_string_lossy().to_string(),
            None => continue,
        };
        let uuid_dirs = match std::fs::read_dir(&date_path) {
            Ok(rd) => rd,
            Err(err) => {
                tracing::error!(
                    "[conversations] chat-dir GC: read {} failed: {err}",
                    date_path.display()
                );
                continue;
            }
        };
        for uuid_entry in uuid_dirs.filter_map(Result::ok) {
            let uuid_path = uuid_entry.path();
            if !uuid_path.is_dir() {
                continue;
            }
            // Match by the layout-invariant `(<date>, <uuid>)` tail, not the full
            // path — see the `live` set above.
            let uuid_key = uuid_entry.file_name().to_string_lossy().to_string();
            if live.contains(&(date_key.clone(), uuid_key)) {
                continue;
            }
            // Old enough to reclaim? Unknown age (mtime unreadable / in the
            // future) → treat as fresh and spare it (a GC should leak before it
            // deletes something possibly in use). A zero threshold short-circuits
            // to "always stale" so tests don't race the filesystem clock.
            let stale_enough = stale.is_zero()
                || uuid_path
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|m| now.duration_since(m).ok())
                    .is_some_and(|age| age >= stale);
            if !stale_enough {
                continue;
            }
            match std::fs::remove_dir_all(&uuid_path) {
                Ok(()) => removed += 1,
                Err(err) => tracing::error!(
                    "[conversations] chat-dir GC: remove {} failed: {err}",
                    uuid_path.display()
                ),
            }
        }
        // Best-effort: drop the date bucket if it is now empty (`remove_dir` only
        // succeeds on an empty dir, so this never touches a bucket with survivors).
        let _ = std::fs::remove_dir(&date_path);
    }

    Ok(removed)
}

/// Core logic for creating a folderless "chat mode" conversation. Mirrors
/// Codex's date-grouped session dirs: each chat conversation gets its own
/// scratch directory under `<data_dir>/chat-sessions/<YYYY-MM-DD>/<uuid>/` plus a
/// dedicated hidden chat folder (`folder.kind = 'chat'`) pointing at it, so the
/// NOT-NULL `folder_id` FK stays satisfied. Called lazily on first prompt send — never before — so
/// merely selecting "no-folder mode" writes nothing to the DB. Shared by the
/// Tauri command and the web handler.
///
/// `existing_dir`: when the frontend already eagerly created a scratch dir (to
/// connect ACP before sending), pass it here so this reuses it instead of
/// minting a second one — keeping the connection's cwd put across the lazy
/// create. `None` mints a fresh dir (the send-before-dir-ready fallback).
/// `create_dir_all` is idempotent, so re-ensuring an existing dir is harmless.
pub async fn create_chat_conversation_core(
    conn: &sea_orm::DatabaseConnection,
    data_dir: &std::path::Path,
    agent_type: AgentType,
    title: Option<String>,
    existing_dir: Option<&str>,
) -> Result<CreateChatConversationResult, AppCommandError> {
    let path = match existing_dir {
        Some(dir) => {
            std::fs::create_dir_all(dir).map_err(AppCommandError::io)?;
            dir.to_string()
        }
        None => create_chat_dir_core(data_dir)?,
    };

    let folder = folder_service::add_chat_folder(conn, &path)
        .await
        .map_err(AppCommandError::from)?;

    // A fresh empty scratch dir has no git repo, so skip branch detection — this
    // also keeps the composer/top-bar branch pickers hidden in chat mode. No
    // transaction spans the folder + conversation inserts (the service calls take
    // a plain connection), so if the conversation insert fails, compensate by
    // soft-deleting the just-created hidden folder — otherwise it would linger as
    // an orphan (active, conversation-less, never reached by the delete path) and
    // pollute the active-folder scope.
    let model = match conversation_service::create_chat(conn, folder.id, agent_type, title, None)
        .await
    {
        Ok(model) => model,
        Err(create_err) => {
            if let Err(cleanup_err) = folder_service::remove_folder(conn, &folder.path).await {
                tracing::error!(
                        "[conversations] failed to clean up orphan chat folder {} after conversation create error: {cleanup_err}",
                        folder.id
                    );
            }
            return Err(AppCommandError::from(create_err));
        }
    };

    Ok(CreateChatConversationResult {
        conversation_id: model.id,
        folder_id: folder.id,
        folder,
    })
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn create_chat_conversation(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    agent_type: AgentType,
    title: Option<String>,
    existing_dir: Option<String>,
) -> Result<CreateChatConversationResult, AppCommandError> {
    use tauri::Manager;
    let data_dir = app
        .path()
        .app_data_dir()
        .map(|p| crate::paths::resolve_effective_data_dir(&p))
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    let result = create_chat_conversation_core(
        &db.conn,
        &data_dir,
        agent_type,
        title,
        existing_dir.as_deref(),
    )
    .await?;
    emit_conversation_upsert(&EventEmitter::Tauri(app), &db.conn, result.conversation_id).await;
    Ok(result)
}

/// Eagerly create a chat-mode scratch directory (no DB rows) and return its
/// path, so the frontend can connect ACP at a real cwd the instant the user
/// selects "no-folder mode" — before any first prompt. The hidden folder +
/// conversation are still created lazily on first send (reusing this dir).
#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn create_chat_dir(
    app: tauri::AppHandle,
) -> Result<CreateChatDirResult, AppCommandError> {
    use tauri::Manager;
    let data_dir = app
        .path()
        .app_data_dir()
        .map(|p| crate::paths::resolve_effective_data_dir(&p))
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    let path = create_chat_dir_core(&data_dir)?;
    Ok(CreateChatDirResult { path })
}

async fn detect_git_branch(path: &str) -> Option<String> {
    let output = crate::process::tokio_command("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(path)
        .output()
        .await
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if branch.is_empty() || branch == "HEAD" {
        return None;
    }
    Some(branch)
}

pub async fn update_conversation_status_core(
    conn: &sea_orm::DatabaseConnection,
    conversation_id: i32,
    status: String,
) -> Result<(), AppCommandError> {
    let status_enum: conversation::ConversationStatus =
        serde_json::from_value(serde_json::Value::String(status)).map_err(|e| {
            AppCommandError::invalid_input("Invalid conversation status").with_detail(e.to_string())
        })?;
    conversation_service::update_status(conn, conversation_id, status_enum)
        .await
        .map_err(AppCommandError::from)
}

pub async fn update_conversation_model_core(
    conn: &sea_orm::DatabaseConnection,
    conversation_id: i32,
    model: String,
) -> Result<(), AppCommandError> {
    let model = model.trim().to_string();
    if model.is_empty() {
        return Err(AppCommandError::invalid_input(
            "Conversation model cannot be empty",
        ));
    }
    conversation_service::update_model(conn, conversation_id, Some(model))
        .await
        .map_err(AppCommandError::from)
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn update_conversation_model(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    conversation_id: i32,
    model: String,
) -> Result<(), AppCommandError> {
    update_conversation_model_core(&db.conn, conversation_id, model).await?;
    emit_conversation_upsert(&EventEmitter::Tauri(app), &db.conn, conversation_id).await;
    Ok(())
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn update_conversation_status(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    conversation_id: i32,
    status: String,
) -> Result<(), AppCommandError> {
    use tauri::Manager;

    update_conversation_status_core(&db.conn, conversation_id, status).await?;
    let chat_channel_manager = app.state::<crate::chat_channel::manager::ChatChannelManager>();
    let emitter = EventEmitter::Tauri(app.clone());
    let context = ConversationTitleContext {
        conn: &db.conn,
        emitter: &emitter,
        chat_channel_manager: &chat_channel_manager,
    };
    conversation_title::notify_current(&context, conversation_id).await;
    Ok(())
}

pub(crate) async fn update_conversation_title_core(
    context: &ConversationTitleContext<'_>,
    conversation_id: i32,
    title: String,
) -> Result<(), AppCommandError> {
    conversation_title::update_manual(context, conversation_id, title)
        .await
        .map_err(AppCommandError::from)
}

async fn sync_conversation_title_until_current(
    conn: &sea_orm::DatabaseConnection,
    chat_channel_manager: &crate::chat_channel::manager::ChatChannelManager,
    conversation_id: i32,
) {
    let mut sent: Option<String> = None;
    loop {
        let summary = match conversation_service::get_by_id(conn, conversation_id).await {
            Ok(summary) => summary,
            Err(error) => {
                tracing::warn!(
                    conversation_id,
                    error = %error,
                    "[conversations] failed to load authoritative title for channel sync"
                );
                return;
            }
        };
        let Some(title) = summary.title else {
            return;
        };
        if sent.as_deref() == Some(title.as_str()) {
            return;
        }
        chat_channel_manager
            .sync_conversation_title(conn, conversation_id, &title)
            .await;
        sent = Some(title);
    }
}

pub(crate) fn spawn_conversation_title_channel_sync(
    context: &ConversationTitleContext<'_>,
    conversation_id: i32,
) {
    let conn = context.conn.clone();
    let chat_channel_manager = context.chat_channel_manager.clone_ref();
    drop(tokio::spawn(async move {
        sync_conversation_title_until_current(&conn, &chat_channel_manager, conversation_id).await;
    }));
}

/// Emit sidebar updates inline and propagate channel titles in detached tasks.
/// The detached tasks re-read the authoritative DB title before each send so
/// rapid renames converge on the latest value without blocking callers.
pub(crate) async fn notify_conversation_title_updates(
    context: &ConversationTitleContext<'_>,
    changed_ids: Vec<i32>,
) -> tokio::task::JoinHandle<()> {
    let mut unique_ids = HashSet::new();
    let mut conversation_ids = Vec::new();
    for conversation_id in changed_ids {
        if unique_ids.insert(conversation_id) {
            emit_conversation_upsert(context.emitter, context.conn, conversation_id).await;
            conversation_ids.push(conversation_id);
        }
    }

    let conn = context.conn.clone();
    let chat_channel_manager = context.chat_channel_manager.clone_ref();
    tokio::spawn(async move {
        for conversation_id in conversation_ids {
            sync_conversation_title_until_current(&conn, &chat_channel_manager, conversation_id)
                .await;
        }
    })
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn update_conversation_title(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    chat_channel_manager: tauri::State<'_, crate::chat_channel::manager::ChatChannelManager>,
    conversation_id: i32,
    title: String,
) -> Result<(), AppCommandError> {
    let emitter = EventEmitter::Tauri(app);
    let context = ConversationTitleContext {
        conn: &db.conn,
        emitter: &emitter,
        chat_channel_manager: &chat_channel_manager,
    };
    update_conversation_title_core(&context, conversation_id, title).await?;
    Ok(())
}

pub async fn update_conversation_pinned_core(
    conn: &sea_orm::DatabaseConnection,
    conversation_id: i32,
    pinned: bool,
) -> Result<(), AppCommandError> {
    conversation_service::update_pin(conn, conversation_id, pinned)
        .await
        .map_err(AppCommandError::from)
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn update_conversation_pinned(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    conversation_id: i32,
    pinned: bool,
) -> Result<(), AppCommandError> {
    update_conversation_pinned_core(&db.conn, conversation_id, pinned).await?;
    emit_conversation_upsert(&EventEmitter::Tauri(app), &db.conn, conversation_id).await;
    Ok(())
}

pub async fn delete_conversation_core(
    conn: &sea_orm::DatabaseConnection,
    conversation_id: i32,
) -> Result<(), AppCommandError> {
    conversation_service::soft_delete(conn, conversation_id)
        .await
        .map_err(AppCommandError::from)
}

/// When the deleted conversation was backed by a dedicated hidden chat folder,
/// soft-delete that folder too so it stops counting toward `list_all`'s active
/// folder scope. The per-conversation scratch dir on disk is intentionally left
/// in place (symmetric with conversation soft-delete keeping session files; a
/// future GC can prune dirs whose folder is soft-deleted). Best effort —
/// failures are logged, never propagated. `folder_id` must be captured BEFORE
/// the conversation soft-delete.
pub async fn cleanup_chat_folder_for_deleted_conversation(
    conn: &sea_orm::DatabaseConnection,
    folder_id: i32,
) {
    match folder_service::get_folder_by_id(conn, folder_id).await {
        Ok(Some(folder)) if folder.kind == FolderKind::Chat => {
            // Only retire the hidden folder once it backs no remaining
            // (non-deleted) conversations, so deleting one chat conversation can
            // never hide another that happens to share the folder. (Normally a
            // chat folder backs exactly one conversation, but this keeps the
            // delete path safe regardless.)
            match conversation_service::list_by_folder(conn, folder_id, None, None, None, None).await
            {
                Ok(remaining) if remaining.is_empty() => {
                    if let Err(e) = folder_service::remove_folder(conn, &folder.path).await {
                        tracing::error!(
                            "[conversations] chat folder cleanup failed (folder {folder_id}): {e}"
                        );
                    }
                }
                Ok(_) => {}
                Err(e) => tracing::error!(
                    "[conversations] chat folder conversation check failed (folder {folder_id}): {e}"
                ),
            }
        }
        Ok(_) => {}
        Err(e) => {
            tracing::error!("[conversations] chat folder lookup failed (folder {folder_id}): {e}")
        }
    }
}

/// Full conversation-delete orchestration shared by the Tauri command and the web
/// handler: capture the backing folder BEFORE the soft-delete (so a hidden chat
/// folder can be retired afterward), soft-delete, broadcast the deletion, then run
/// the tab + chat-folder cleanups. The thin `delete_conversation_core` primitive
/// stays event-free for internal/test callers, so the orchestration lives here.
pub async fn delete_conversation_with_cleanup_core(
    emitter: &EventEmitter,
    conn: &sea_orm::DatabaseConnection,
    conversation_id: i32,
) -> Result<(), AppCommandError> {
    // Capture the backing folder AND parent before the soft-delete: a hidden
    // chat folder is retired afterward, and a deleted delegation child must
    // re-broadcast its parent so the parent's child_count (hence its chevron)
    // converges from the DB aggregate.
    let pre = conversation_service::get_by_id(conn, conversation_id)
        .await
        .ok();
    let folder_id = pre.as_ref().map(|c| c.folder_id);
    let parent_id = pre.as_ref().and_then(|c| c.parent_id);
    delete_conversation_core(conn, conversation_id).await?;
    emit_conversation_deleted(emitter, conversation_id);
    // A removed delegation child drops its parent's child_count (→ 0 hides the
    // chevron). Re-emit the parent from the authoritative aggregate so every
    // client converges — symmetric with the create-time parent re-emit.
    if let Some(parent_id) = parent_id {
        emit_conversation_upsert(emitter, conn, parent_id).await;
    }
    cleanup_tabs_for_deleted_conversation(emitter, conn, conversation_id).await;
    if let Some(folder_id) = folder_id {
        cleanup_chat_folder_for_deleted_conversation(conn, folder_id).await;
    }
    Ok(())
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn delete_conversation(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    conversation_id: i32,
) -> Result<(), AppCommandError> {
    let emitter = EventEmitter::Tauri(app);
    delete_conversation_with_cleanup_core(&emitter, &db.conn, conversation_id).await
}

fn compute_stats(all_conversations: &[ConversationSummary]) -> AgentStats {
    let mut total_messages: u32 = 0;
    let mut counts: HashMap<AgentType, u32> = HashMap::new();

    for conversation in all_conversations {
        total_messages += conversation.message_count;
        *counts.entry(conversation.agent_type).or_insert(0) += 1;
    }

    let mut by_agent: Vec<AgentConversationCount> = counts
        .into_iter()
        .map(|(agent_type, conversation_count)| AgentConversationCount {
            agent_type,
            conversation_count,
        })
        .collect();
    by_agent.sort_by_key(|b| std::cmp::Reverse(b.conversation_count));

    AgentStats {
        total_conversations: all_conversations.len() as u32,
        total_messages,
        by_agent,
    }
}

fn parse_error_to_app_error(error: ParseError) -> AppCommandError {
    match error {
        ParseError::ConversationNotFound(id) => {
            AppCommandError::not_found("Conversation not found").with_detail(id)
        }
        ParseError::InvalidData(message) => {
            AppCommandError::invalid_input("Invalid conversation data").with_detail(message)
        }
        ParseError::Io(err) => AppCommandError::io(err),
        ParseError::Json(err) => {
            AppCommandError::invalid_input("Failed to parse conversation file")
                .with_detail(err.to_string())
        }
        ParseError::Db(err) => AppCommandError::database_error("Database operation failed")
            .with_detail(err.to_string()),
    }
}
