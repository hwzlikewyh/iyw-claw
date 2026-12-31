//! Automation CRUD commands. The `*_core` fns are mode-agnostic (plain
//! references, no `tauri::State`) and emit [`AUTOMATION_CHANGED_EVENT`] so both
//! the Tauri command wrappers and the Axum handlers share one code path. The
//! `#[tauri::command]` wrappers are desktop-only and build an
//! `EventEmitter::Tauri` from the `AppHandle`.

use std::path::Path;

#[cfg(feature = "tauri-runtime")]
use std::path::PathBuf;

use chrono::{DateTime, Utc};

#[cfg(feature = "tauri-runtime")]
use tauri::Manager;

use crate::app_error::AppCommandError;
use crate::automation::default_folder::ensure_default_folder;
use crate::automation::default_mode::enforce_automatic_mode;
use crate::commands::folders::emit_folder_upsert;
use crate::db::error::DbError;
use crate::db::service::automation_service;
use crate::db::AppDatabase;
use crate::models::{AutomationDraft, AutomationInfo, AutomationRunInfo, AutomationTemplateInfo};
use crate::web::event_bridge::{
    emit_event, AutomationChange, EventEmitter, AUTOMATION_CHANGED_EVENT,
};

// ── shared business logic (both modes) ──────────────────────────────────────

pub async fn automation_list_core(db: &AppDatabase) -> Result<Vec<AutomationInfo>, DbError> {
    automation_service::list(&db.conn).await
}

pub async fn automation_template_list_core(
    db: &AppDatabase,
) -> Result<Vec<AutomationTemplateInfo>, AppCommandError> {
    let templates = crate::commands::skill_market::list_automation_templates(&db.conn).await?;
    Ok(templates
        .into_iter()
        .map(|template| AutomationTemplateInfo {
            id: template.id,
            template_key: template.template_key,
            title_key: template.title_key,
            description_key: template.description_key,
            prompt: template.prompt,
            trigger_kind: template.trigger_kind,
            cron: template.cron,
        })
        .collect())
}

pub async fn automation_get_core(db: &AppDatabase, id: i32) -> Result<AutomationInfo, DbError> {
    automation_service::get(&db.conn, id).await
}

pub async fn automation_runs_core(
    db: &AppDatabase,
    automation_id: i32,
    limit: u64,
) -> Result<Vec<AutomationRunInfo>, DbError> {
    automation_service::list_runs(&db.conn, automation_id, limit).await
}

// 插件使用已获授权的原会话目录，创建计划不应再生成空项目。
fn needs_default_folder(draft: &AutomationDraft) -> bool {
    draft.root_folder_id.is_none()
        && draft.config.get("bot_target").is_none()
        && draft.config.get("social_collection").is_none()
}

pub async fn automation_create_core(
    emitter: &EventEmitter,
    db: &AppDatabase,
    data_dir: &Path,
    draft: AutomationDraft,
) -> Result<AutomationInfo, DbError> {
    let draft = enforce_automatic_mode(draft);
    let create_folder = needs_default_folder(&draft);
    let created = automation_service::create(&db.conn, draft).await?;
    let folder = if create_folder {
        match ensure_default_folder(db, data_dir, created.id).await {
            Ok(folder) => Some(folder),
            Err(error) => {
                compensate_failed_create(db, created.id, &error).await;
                return Err(error);
            }
        }
    } else {
        None
    };
    if let Some(folder) = &folder {
        if let Err(error) =
            automation_service::set_root_folder_if_missing(&db.conn, created.id, folder.id).await
        {
            compensate_failed_create(db, created.id, &error).await;
            return Err(error);
        }
    }
    let info = automation_service::get(&db.conn, created.id).await?;
    notify_schedule_changed();
    if let Some(folder) = folder {
        emit_folder_upsert(emitter, folder);
    }
    emit_event(
        emitter,
        AUTOMATION_CHANGED_EVENT,
        AutomationChange::Upsert { id: info.id },
    );
    Ok(info)
}

pub async fn automation_update_core(
    emitter: &EventEmitter,
    db: &AppDatabase,
    data_dir: &Path,
    id: i32,
    draft: AutomationDraft,
) -> Result<AutomationInfo, DbError> {
    let mut draft = enforce_automatic_mode(draft);
    let folder = if needs_default_folder(&draft) {
        let folder = ensure_default_folder(db, data_dir, id).await?;
        draft.root_folder_id = Some(folder.id);
        Some(folder)
    } else {
        None
    };
    let info = automation_service::update(&db.conn, id, draft).await?;
    notify_schedule_changed();
    if let Some(folder) = folder {
        emit_folder_upsert(emitter, folder);
    }
    emit_event(
        emitter,
        AUTOMATION_CHANGED_EVENT,
        AutomationChange::Upsert { id: info.id },
    );
    Ok(info)
}

async fn compensate_failed_create(db: &AppDatabase, id: i32, cause: &DbError) {
    if let Err(cleanup_error) = automation_service::delete(&db.conn, id).await {
        tracing::error!(
            automation_id = id,
            error = %cleanup_error,
            cause = %cause,
            "[automation] failed to compensate a default-folder create error"
        );
    }
}

pub async fn automation_set_enabled_core(
    emitter: &EventEmitter,
    db: &AppDatabase,
    id: i32,
    enabled: bool,
) -> Result<AutomationInfo, DbError> {
    let info = automation_service::set_enabled(&db.conn, id, enabled).await?;
    notify_schedule_changed();
    emit_event(
        emitter,
        AUTOMATION_CHANGED_EVENT,
        AutomationChange::Upsert { id: info.id },
    );
    Ok(info)
}

pub async fn automation_delete_core(
    emitter: &EventEmitter,
    db: &AppDatabase,
    id: i32,
) -> Result<(), DbError> {
    automation_service::delete(&db.conn, id).await?;
    notify_schedule_changed();
    emit_event(
        emitter,
        AUTOMATION_CHANGED_EVENT,
        AutomationChange::Deleted { id },
    );
    Ok(())
}

pub async fn automation_mark_seen_core(db: &AppDatabase) -> Result<(), DbError> {
    automation_service::mark_all_seen(&db.conn).await
}

fn notify_schedule_changed() {
    #[cfg(feature = "tauri-runtime")]
    crate::automation::keep_awake::notify_changed();
}

/// Editor "next run" preview. Authoritative — shares the exact cron evaluator the
/// scheduler uses, so the previewed time can never diverge from the actual fire.
pub fn automation_compute_next_run_core(
    cron: &str,
    timezone: &str,
) -> Result<Option<DateTime<Utc>>, DbError> {
    automation_service::compute_next_run(cron, timezone, Utc::now())
}

// ── Tauri command wrappers (desktop only) ───────────────────────────────────

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn automation_list(
    db: tauri::State<'_, AppDatabase>,
) -> Result<Vec<AutomationInfo>, DbError> {
    automation_list_core(&db).await
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn automation_get(
    db: tauri::State<'_, AppDatabase>,
    id: i32,
) -> Result<AutomationInfo, DbError> {
    automation_get_core(&db, id).await
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn automation_template_list(
    db: tauri::State<'_, AppDatabase>,
) -> Result<Vec<AutomationTemplateInfo>, AppCommandError> {
    automation_template_list_core(&db).await
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn automation_runs(
    db: tauri::State<'_, AppDatabase>,
    automation_id: i32,
    limit: u64,
) -> Result<Vec<AutomationRunInfo>, DbError> {
    automation_runs_core(&db, automation_id, limit).await
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn automation_create(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    draft: AutomationDraft,
) -> Result<AutomationInfo, DbError> {
    let data_dir = desktop_data_dir(&app)?;
    automation_create_core(&EventEmitter::Tauri(app), &db, &data_dir, draft).await
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn automation_update(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    id: i32,
    draft: AutomationDraft,
) -> Result<AutomationInfo, DbError> {
    let data_dir = desktop_data_dir(&app)?;
    automation_update_core(&EventEmitter::Tauri(app), &db, &data_dir, id, draft).await
}

#[cfg(feature = "tauri-runtime")]
fn desktop_data_dir(app: &tauri::AppHandle) -> Result<PathBuf, DbError> {
    app.path()
        .app_data_dir()
        .map(|path| crate::paths::resolve_effective_data_dir(&path))
        .map_err(|error| DbError::Validation(format!("failed to resolve app data dir: {error}")))
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn automation_set_enabled(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    id: i32,
    enabled: bool,
) -> Result<AutomationInfo, DbError> {
    automation_set_enabled_core(&EventEmitter::Tauri(app), &db, id, enabled).await
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn automation_delete(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    id: i32,
) -> Result<(), DbError> {
    automation_delete_core(&EventEmitter::Tauri(app), &db, id).await
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn automation_mark_seen(db: tauri::State<'_, AppDatabase>) -> Result<(), DbError> {
    automation_mark_seen_core(&db).await
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn automation_compute_next_run(
    cron: String,
    timezone: String,
) -> Result<Option<DateTime<Utc>>, DbError> {
    automation_compute_next_run_core(&cron, &timezone)
}

// ── engine-dispatched ops (manual run / cancel) ─────────────────────────────

/// Manual "Run now" — fire immediately, bypassing the schedule. Returns the new
/// run id. Routes through the process-global engine (spawned in both modes).
pub async fn automation_run_now_core(automation_id: i32) -> Result<i32, DbError> {
    let engine = crate::automation::engine()
        .ok_or_else(|| DbError::Validation("automation engine not running".to_string()))?;
    engine
        .run_automation(automation_id, "manual", None)
        .await
        .map_err(DbError::Validation)
}

/// Cancel an in-flight (or clear a wedged) run.
pub async fn automation_cancel_run_core(run_id: i32) -> Result<(), DbError> {
    let engine = crate::automation::engine()
        .ok_or_else(|| DbError::Validation("automation engine not running".to_string()))?;
    engine.cancel_run(run_id).await.map_err(DbError::Validation)
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn automation_run_now(automation_id: i32) -> Result<i32, DbError> {
    automation_run_now_core(automation_id).await
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn automation_cancel_run(run_id: i32) -> Result<(), DbError> {
    automation_cancel_run_core(run_id).await
}
