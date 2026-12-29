use super::{desktop::Task, desktop_cache, direct_installer, preferences, release, silent_safety};
use super::installer_protocol::{capabilities, spawn_installer, wait_ready, HANDOFF_POLL, HANDOFF_TIMEOUT};
use std::time::Duration;
use tauri::Manager;
use tauri_plugin_updater::Update;
use tokio::process::Command;

use crate::acp::{manager::ConnectionManager, types::ConnectionStatus};

const DRAFT_STARTUP_GRACE: Duration = Duration::from_secs(5);

async fn recheck(task: &Task, update: &Update, silent: bool) -> Result<(), String> {
    let idle = if silent {
        silent_safety::IDLE_DELAY
    } else {
        Duration::ZERO
    };
    if !task.force_resume {
        if let Some(reason) = silent_safety::task_blocker_with_idle_delay(&task.app, idle).await? {
            return Err(format!("update_blocked:{reason}"));
        }
    }
    let settings = preferences::load(&task.conn)
        .await
        .map_err(|e| e.to_string())?;
    let ext = release::extensions(update).map_err(|error| error.to_string())?;
    let channel = ext.channel.ok_or("Missing release channel")?.as_str();
    if !super::promotion::accepts_channel(&settings, channel, ext.release_id.as_deref()) {
        return Err("Update channel changed".into());
    }
    if silent
        && (!settings.silent_auto_update
            || !settings.auto_check
            || silent_safety::blocker(&task.app).is_some()
            || settings.suppresses(
                &update.version,
                update.raw_json["update_policy"] == "required",
            ))
    {
        return Err("Automatic update deferred because eligibility changed".into());
    }
    Ok(())
}

fn arguments(command: &mut Command, task: &Task, update: &Update) -> Result<(), String> {
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let root = crate::desktop_bootstrap::resolve_install_root(&current)
        .ok_or("Installed app root is unavailable")?;
    let ext = release::extensions(update).map_err(|e| e.to_string())?;
    let package_kind = if super::direct_payload::selected(update) {
        "app_payload_zip"
    } else {
        "nsis"
    };
    command
        .arg("--update-install-dir")
        .arg(root)
        .arg("--update-package-cache")
        .arg(desktop_cache::cache_path(&task.app, update)?)
        .args([
            "--update-version",
            &update.version,
            "--update-url",
            update.download_url.as_str(),
            "--update-signature",
            &update.signature,
            "--update-package-kind",
            package_kind,
            "--update-channel",
            ext.channel.ok_or("Missing release channel")?.as_str(),
        ])
        .arg("--update-size")
        .arg(ext.size.ok_or("Missing payload size")?.to_string())
        .arg("--update-sha256")
        .arg(ext.sha256.ok_or("Missing payload digest")?)
        .arg("--update-release-id")
        .arg(ext.release_id.ok_or("Missing release ID")?);
    Ok(())
}

async fn wait_for_draft_startup(task: &Task, silent: bool) {
    if silent || task.force_resume || task.relaunch_claimed {
        return;
    }
    let manager = task.app.state::<ConnectionManager>();
    let deadline = tokio::time::Instant::now() + DRAFT_STARTUP_GRACE;
    let mut waited = false;
    while tokio::time::Instant::now() < deadline {
        let starting = manager.connections.lock().await.values().any(|connection| {
            connection.state.try_read().is_ok_and(|state| {
                state.status == ConnectionStatus::Connecting
                    && state.conversation_id.is_none()
                    && state.requested_external_id.is_none()
                    && !state.is_delegation_child
            })
        });
        if !starting {
            return;
        }
        if !waited {
            tracing::info!(
                "[app-update] waiting briefly for an unlinked Agent connection to initialize"
            );
            waited = true;
        }
        tokio::time::sleep(HANDOFF_POLL).await;
    }
}

pub(super) async fn launch(task: &Task, update: &Update, silent: bool) -> Result<(), String> {
    let installer = direct_installer::prepared(task, update).await?;
    capabilities(&installer.path, super::direct_payload::selected(update)).await?;
    wait_for_draft_startup(task, silent).await;
    // 不让单项环境更新和向导同时使用同一组件缓存或创建待提交事务。
    let _writer = tokio::time::timeout(HANDOFF_TIMEOUT, crate::managed_environment::lock_writer())
        .await
        .map_err(|_| "运行环境仍在准备，请稍后重试。当前应用将保持运行。")?;
    recheck(task, update, silent).await?;
    let directory = tempfile::Builder::new()
        .prefix("iyw-update-handoff-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    let ready = directory.path().join("ready.json");
    let mut command = crate::process::tokio_command(&installer.path);
    command.current_dir(
        installer
            .path
            .parent()
            .ok_or("Invalid installer directory")?,
    );
    command.arg(if silent {
        "--update-silent"
    } else {
        "--update-mode"
    });
    command.env(
        "IYW_UPDATE_DISPLAY_PERCENT",
        crate::commands::app_update::update_display_percent().to_string(),
    );
    arguments(&mut command, task, update)?;
    let mut child = spawn_installer(&mut command, &ready, true)?;
    wait_ready(&mut child, &ready).await?;
    wait_for_draft_startup(task, silent).await;
    if task.force_resume {
        recheck(task, update, silent).await?;
    }
    let _manual_relaunch = if silent || task.relaunch_claimed {
        None
    } else if task.force_resume {
        Some(super::task_recovery::pause(task).await?)
    } else {
        Some(
            task.app
                .state::<ConnectionManager>()
                .claim_relaunch()
                .await
                .map_err(|e| e.to_string())?,
        )
    };
    // 下载、校验及准备期间用户可能恢复操作；退出前再次检查。
    if !task.force_resume {
        recheck(task, update, silent).await?;
    }
    super::state::set_installing(&task.handle, &task.emitter());
    directory.close().map_err(|e| e.to_string())?;
    tracing::info!(version=%update.version, "[app-update] verified installer ready; shutting down normally");
    shutdown(task).await
}

async fn shutdown(task: &Task) -> Result<(), String> {
    let app = task.app.clone();
    tokio::task::spawn_blocking(move || {
        crate::desktop_shutdown::shutdown_blocking(
            &app,
            crate::desktop_shutdown::ShutdownReason::WindowsUpdate,
        )
    })
    .await
    .map_err(|e| e.to_string())?;
    task.app.cleanup_before_exit();
    // 不执行 Child 的 kill_on_drop：向导已接手，并等待这个父进程正常退出。
    std::process::exit(0);
}
