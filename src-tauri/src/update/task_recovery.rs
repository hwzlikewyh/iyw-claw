#[cfg(feature = "tauri-runtime")]
use tauri::Manager;
use tokio::sync::Mutex;

use super::{recovery_resume, recovery_store, state};
use crate::db::AppDatabase;
use crate::web::event_bridge::EventEmitter;
use crate::acp::{
    manager::{ConnectionManager, RelaunchClaim},
    update_tasks,
};

static RECOVERY_LOCK: Mutex<()> = Mutex::const_new(());
// Windows 向导只等待父进程 60 秒，为正常退出和资源清理保留时间。
const PAUSE_BATCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

pub(crate) async fn discard_user_cancelled(
    db: &sea_orm::DatabaseConnection,
    conversation_id: i32,
) -> Result<(), String> {
    let _lock = RECOVERY_LOCK.lock().await;
    let mut recovery = recovery_store::load()?;
    let cancelled = recovery
        .tasks
        .iter()
        .filter(|entry| entry.conversation_id == conversation_id)
        .map(|entry| entry.input_id.clone())
        .collect::<Vec<_>>();
    if cancelled.is_empty() {
        return Ok(());
    }
    for id in cancelled {
        crate::db::service::agent_input_outbox_service::delete_waiting(db, &id)
            .await
            .map_err(|error| error.to_string())?;
    }
    recovery
        .tasks
        .retain(|entry| entry.conversation_id != conversation_id);
    recovery_store::save(&recovery)
}

pub(super) struct RecoveryTask<'a> {
    pub db: &'a AppDatabase,
    pub manager: &'a ConnectionManager,
    pub handle: &'a state::AppUpdateStateHandle,
    pub emitter: EventEmitter,
}

#[cfg(feature = "tauri-runtime")]
impl<'a> From<&'a super::desktop::Task> for RecoveryTask<'a> {
    fn from(task: &'a super::desktop::Task) -> Self {
        Self {
            db: task.app.state::<AppDatabase>().inner(),
            manager: task.app.state::<ConnectionManager>().inner(),
            handle: &task.handle,
            emitter: task.emitter(),
        }
    }
}

#[cfg(feature = "server-runtime")]
impl<'a> From<&'a crate::app_state::AppState> for RecoveryTask<'a> {
    fn from(state: &'a crate::app_state::AppState) -> Self {
        Self {
            db: &state.db,
            manager: &state.connection_manager,
            handle: &state.update_state,
            emitter: state.emitter.clone(),
        }
    }
}

#[cfg(feature = "tauri-runtime")]
pub(super) async fn pause(task: &super::desktop::Task) -> Result<RelaunchClaim, String> {
    pause_for_update(&task.into()).await
}

pub(super) async fn pause_for_update(task: &RecoveryTask<'_>) -> Result<RelaunchClaim, String> {
    let manager = task.manager;
    let claim = manager
        .claim_update_pause()
        .map_err(|error| error.to_string())?;
    state::mutate(task.handle, &task.emitter, |state| {
        state.status = state::AppUpdateLifecycle::PreparingRestart;
    });
    match tokio::time::timeout(PAUSE_BATCH_TIMEOUT, save_and_pause(task, manager)).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            tracing::warn!(%error, "[app-update] proceeding after task recovery preparation failed")
        }
        Err(_) => {
            tracing::warn!("[app-update] proceeding after task recovery preparation timed out")
        }
    }
    Ok(claim)
}

async fn save_and_pause(task: &RecoveryTask<'_>, manager: &ConnectionManager) -> Result<(), String> {
    let _lock = RECOVERY_LOCK.lock().await;
    let mut recovery = recovery_store::load()?;
    let first_new = recovery.tasks.len();
    for entry in update_tasks::capture(manager, &task.db.conn).await? {
        if recovery
            .tasks
            .iter()
            .all(|old| old.conversation_id != entry.conversation_id)
        {
            recovery.tasks.push(entry);
        }
    }
    if first_new == recovery.tasks.len() {
        return Ok(());
    }
    recovery_store::save(&recovery)?;
    pause_all(manager, &mut recovery, first_new).await?;
    tracing::info!(
        count = recovery.tasks.iter().filter(|entry| entry.armed).count(),
        "[app-update] interrupted tasks saved for restart"
    );
    Ok(())
}

async fn resume(task: &RecoveryTask<'_>) -> Result<(), String> {
    let mut recovery = recovery_store::load()?;
    let mut failure = None;
    let mut index = 0;
    while index < recovery.tasks.len() {
        match recovery_resume::resume(task, &recovery.tasks[index]).await {
            Ok(()) => {
                recovery.tasks.remove(index);
                recovery_store::save(&recovery)?;
            }
            Err(error) => {
                tracing::error!(conversation_id = recovery.tasks[index].conversation_id,
                    %error, "[app-update] task recovery deferred");
                failure = Some(error);
                index += 1;
            }
        }
    }
    match failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

#[cfg(feature = "tauri-runtime")]
pub(super) async fn recover_and_report(task: &super::desktop::Task) {
    recover(&task.into()).await;
}

pub(super) async fn recover(task: &RecoveryTask<'_>) {
    let Ok(_lock) = RECOVERY_LOCK.try_lock() else {
        return;
    };
    state::mutate(task.handle, &task.emitter, |state| {
        state.recovering_tasks = true
    });
    let error = resume(task).await.err();
    state::mutate(task.handle, &task.emitter, |state| {
        state.recovery_error = error;
        state.recovering_tasks = false;
    });
}

#[cfg(feature = "tauri-runtime")]
pub(super) fn spawn(task: super::desktop::Task) {
    tauri::async_runtime::spawn(async move {
        // 等主窗口建立后再恢复，避免在同步 setup 阶段启动 Agent。
        loop {
            if task.app.get_webview_window("main").is_some() {
                break;
            }
            if crate::desktop_shutdown::is_quitting() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        recover_and_report(&task).await;
    });
}

async fn pause_all(
    manager: &ConnectionManager,
    recovery: &mut recovery_store::Recovery,
    first_new: usize,
) -> Result<(), String> {
    for index in first_new..recovery.tasks.len() {
        recovery.tasks[index].armed = true;
        recovery_store::save(recovery)?;
        match update_tasks::pause(manager, &recovery.tasks[index]).await {
            Ok(keep) => {
                recovery.tasks[index].armed = keep;
                recovery_store::save(recovery)?;
            }
            Err(error) => {
                tracing::warn!(%error, conversation_id = recovery.tasks[index].conversation_id,
                "[app-update] task will be stopped during shutdown")
            }
        }
    }
    Ok(())
}
