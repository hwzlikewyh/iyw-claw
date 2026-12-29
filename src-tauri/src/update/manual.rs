//! 用户更新策略独立于全局静默更新设置，窗口关闭后仍由后端执行。
use std::time::Duration;

use serde::Deserialize;
use tauri::Manager;

use super::{
    desktop::{self, Task},
    offer, preferences, silent_safety, state, task_recovery,
};
use crate::acp::manager::ConnectionManager;
use crate::app_error::AppCommandError;
use state::{AppUpdateLifecycle as Lifecycle, AppUpdateState};

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InstallMode {
    #[default]
    Now,
    AfterTasks,
    ForceResume,
    CancelWaiting,
    RetryRecovery,
}

pub fn install(mut task: Task, mode: InstallMode) -> Result<AppUpdateState, AppCommandError> {
    if mode == InstallMode::CancelWaiting {
        return Ok(super::manual_wait::cancel(&task));
    }
    if mode == InstallMode::RetryRecovery {
        let snapshot = state::snapshot(&task.handle);
        if matches!(
            snapshot.status,
            Lifecycle::Installing | Lifecycle::PreparingRestart | Lifecycle::Restarting
        ) {
            return Err(AppCommandError::already_exists("Update is in progress"));
        }
        tauri::async_runtime::spawn(async move {
            task_recovery::recover_and_report(&task).await;
        });
        return Ok(snapshot);
    }
    if mode != InstallMode::ForceResume && state::snapshot(&task.handle).recovering_tasks {
        return Err(AppCommandError::already_exists(
            "update_blocked:recovery_pending",
        ));
    }
    let (started, snapshot, identity) = offer::try_begin(
        &task.handle,
        &task.emitter(),
        mode == InstallMode::ForceResume,
    );
    if !started {
        return Ok(snapshot);
    }
    let identity = identity
        .ok_or_else(|| AppCommandError::configuration_invalid("Missing update identity"))?;
    task.force_resume = mode == InstallMode::ForceResume;
    tauri::async_runtime::spawn(async move {
        if let Err(error) = run(&mut task, &identity, mode).await {
            task.fail(error);
            if task.force_resume {
                task_recovery::recover_and_report(&task).await;
            }
        }
    });
    Ok(snapshot)
}

async fn run(task: &mut Task, identity: &offer::Identity, mode: InstallMode) -> Result<(), String> {
    let settings = current_settings(task, identity).await?;
    let mut update = desktop::checked_update(task, identity, &settings).await?;

    let mut bytes = desktop::load_or_download(task, &mut update).await?;
    let _claim = if mode == InstallMode::AfterTasks {
        drop(bytes);
        let Some(claim) = super::manual_wait::wait(task, identity).await? else {
            return Ok(());
        };
        task.relaunch_claimed = true;
        // 等待可能很久，重新确认发布仍可用，并按当前清单重新校验磁盘缓存。
        let latest = current_settings(task, identity).await?;
        update = desktop::checked_update(task, identity, &latest).await?;
        bytes = desktop::load_or_download(task, &mut update).await?;
        Some(claim)
    } else {
        None
    };
    state::set_installing(&task.handle, &task.emitter());
    if let Err(error) =
        super::digest::record_before_update(&crate::system_skills::data_dir_from_env()).await
    {
        tracing::warn!(%error, "[app-update] failed to record pre-update digest");
    }
    #[cfg(target_os = "windows")]
    if super::direct_payload::uses_installer(&update) {
        drop(bytes);
        return super::direct_handoff::launch(task, &update, false).await;
    }
    install_package(task, (update, bytes), mode).await
}

async fn current_settings(
    task: &Task,
    identity: &offer::Identity,
) -> Result<preferences::UpdatePreferences, String> {
    let settings = preferences::load(&task.conn)
        .await
        .map_err(|error| error.to_string())?;
    if !super::promotion::accepts_channel(
        &settings,
        &identity.channel,
        identity.release_id.as_deref(),
    ) {
        return Err("Update channel changed".into());
    }
    Ok(settings)
}

async fn install_package(
    task: &Task,
    (update, bytes): (tauri_plugin_updater::Update, Vec<u8>),
    mode: InstallMode,
) -> Result<(), String> {
    let manager = task.app.state::<ConnectionManager>();
    let _claim = if task.force_resume {
        Some(task_recovery::pause(task).await?)
    } else if !task.relaunch_claimed {
        check_tasks(task).await?;
        Some(
            manager
                .claim_relaunch()
                .await
                .map_err(|error| error.to_string())?,
        )
    } else {
        None
    };
    desktop::install_verified(&update, bytes)?;
    desktop::finish_install(task, update.version)?;
    if mode != InstallMode::Now && state::try_claim_restart(&task.handle, &task.emitter()) {
        crate::desktop_shutdown::restart(&task.app).await;
    }
    Ok(())
}

pub(super) async fn check_tasks(task: &Task) -> Result<(), String> {
    if let Some(reason) =
        silent_safety::task_blocker_with_idle_delay(&task.app, Duration::ZERO).await?
    {
        return Err(format!("update_blocked:{reason}"));
    }
    Ok(())
}
