//! 桌面更新先预下载并缓存，由用户操作或受保护的后台空闲流程安装。

use sea_orm::DatabaseConnection;
use tauri_plugin_updater::Update;

use crate::web::event_bridge::EventEmitter;

use super::desktop_cache;
use super::offer::{self, Identity};
use super::preferences;
use super::release::{self, AppUpdateInfo, CheckReason, DesktopUpdateRequest};
use super::state::{self, AppUpdateStateHandle};

pub struct Task {
    pub(super) app: tauri::AppHandle,
    pub(super) conn: DatabaseConnection,
    pub(super) handle: AppUpdateStateHandle,
    pub(super) force_resume: bool,
    pub(super) relaunch_claimed: bool,
}

impl Task {
    pub fn new(
        app: &tauri::AppHandle,
        conn: &DatabaseConnection,
        handle: &AppUpdateStateHandle,
    ) -> Self {
        Self {
            app: app.clone(),
            conn: conn.clone(),
            handle: handle.clone(),
            force_resume: false,
            relaunch_claimed: false,
        }
    }

    pub(super) fn emitter(&self) -> EventEmitter {
        EventEmitter::Tauri(self.app.clone())
    }

    pub(super) fn fail(&self, error: String) {
        tracing::error!(%error, "[app-update] desktop update failed");
        state::set_error(&self.handle, &self.emitter(), error);
    }
}

pub(super) async fn install_silently(task: &Task, identity: &Identity) -> Result<bool, String> {
    let update = checked_silent_update(task, identity).await?;
    let Some(bytes) = desktop_cache::load(&task.app, &update).await? else {
        return Err("Prepared update is missing or invalid; check for updates again".to_string());
    };
    let data_dir = crate::system_skills::data_dir_from_env();
    if let Err(error) = super::digest::record_before_update(&data_dir).await {
        tracing::warn!(%error, "[app-update] failed to record pre-update managed-root digest");
    }
    let Some(_guards) = super::silent::claim(task, identity).await? else {
        return Ok(false);
    };
    if !offer::try_begin_prepared(&task.handle, &task.emitter(), identity) {
        return Ok(false);
    }
    tracing::info!(version = %identity.version, "[app-update] silent installation started");
    #[cfg(target_os = "windows")]
    if super::direct_payload::uses_installer(&update) {
        drop(bytes);
        if let Err(error) = super::direct_handoff::launch(task, &update, true).await {
            task.fail(error);
        }
        return Ok(true);
    }
    if let Err(error) = install_verified(&update, bytes)
        .and_then(|_| finish_install(task, update.version))
    {
        task.fail(error);
        return Ok(true);
    }
    restart_after_silent_install(task).await?;
    Ok(true)
}

pub(super) fn install_verified(update: &Update, bytes: Vec<u8>) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if let Some(app) = super::linux_extracted::managed_app_dir().map_err(|error| error.to_string())? {
        return super::linux_extracted::install(&app, &bytes, update)
            .map_err(|error| error.to_string());
    }
    update.install(bytes).map_err(|error| error.to_string())
}

async fn restart_after_silent_install(task: &Task) -> Result<(), String> {
    // Windows 由 NSIS /R 重启；其他平台安装后重新检查，恢复使用就延后。
    #[cfg(not(target_os = "windows"))]
    {
        let preferences = preferences::load(&task.conn)
            .await
            .map_err(|error| error.to_string())?;
        if preferences.silent_auto_update
            && super::silent_safety::blocker(&task.app).is_none()
            && super::silent_safety::task_blocker(&task.app)
                .await?
                .is_none()
            && state::try_claim_restart(&task.handle, &task.emitter())
        {
            tracing::info!("[app-update] restarting after silent installation");
            crate::desktop_shutdown::restart(&task.app).await;
        }
    }
    #[cfg(target_os = "windows")]
    let _ = task;
    Ok(())
}

async fn checked_silent_update(task: &Task, identity: &Identity) -> Result<Update, String> {
    // 安装前重新查询已保存的渠道范围，已下载文件由磁盘缓存复用。
    let mut preferences = preferences::load(&task.conn)
        .await
        .map_err(|error| error.to_string())?;
    preferences.silent_auto_update = true;
    let request = DesktopUpdateRequest {
        app: &task.app,
        preferences: &preferences,
        access_token: None,
    };
    let (_, update) = release::check_desktop_update(&request, CheckReason::Automatic)
        .await
        .map_err(|error| error.to_string())?
        .ok_or("Prepared release is no longer available; check for updates again")?;
    let extensions = release::extensions(&update).map_err(|error| error.to_string())?;
    offer::validate_checked_update(&update, &extensions, identity)?;
    Ok(update)
}

pub fn prefetch(task: Task, checked: (AppUpdateInfo, Update), auto_download: bool) {
    let (info, update) = checked;
    let identity = Identity {
        version: info.version,
        release_id: info.release_id,
        channel: info.channel,
    };
    if !offer::try_prefetch(&task.handle, &task.emitter(), &identity) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tracing::info!(version = %identity.version, auto_download, "[app-update] checking prepared update");
        let mode = if auto_download {
            Preparation::Prefetch
        } else {
            Preparation::Inspect
        };
        match prepare(&task, &update, mode).await {
            Ok(bytes) => offer::finish_prefetch(&task.handle, &task.emitter(), bytes.is_some()),
            Err(error) => task.fail(error),
        }
    });
}

pub(super) async fn checked_update(
    task: &Task,
    identity: &Identity,
    preferences: &preferences::UpdatePreferences,
) -> Result<Update, String> {
    let request = DesktopUpdateRequest {
        app: &task.app,
        preferences,
        access_token: None,
    };
    let (_, update) = release::check_desktop_update(&request, CheckReason::Manual)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "No update available".to_string())?;
    let extensions = release::extensions(&update).map_err(|error| error.to_string())?;
    offer::validate_checked_update(&update, &extensions, identity)?;
    Ok(update)
}

pub(super) async fn load_or_download(task: &Task, update: &Update) -> Result<Vec<u8>, String> {
    prepare(task, update, Preparation::Install)
        .await?
        .ok_or_else(|| "Update is not prepared".into())
}

enum Preparation {
    Inspect,
    Prefetch,
    Install,
}

async fn prepare(
    task: &Task,
    update: &Update,
    mode: Preparation,
) -> Result<Option<Vec<u8>>, String> {
    let ext = release::extensions(update).map_err(|error| error.to_string())?;
    super::download_policy::validate_release(&ext)?;
    #[cfg(target_os = "windows")]
    let (cached, installer) = tokio::try_join!(
        desktop_cache::load(&task.app, update),
        super::direct_installer::pending(task, update),
    )?;
    #[cfg(target_os = "windows")]
    let installer_size = installer.as_ref().map_or(0, |item| item.size);
    #[cfg(not(target_os = "windows"))]
    let (cached, installer_size) = (desktop_cache::load(&task.app, update).await?, 0_u64);
    if matches!(mode, Preparation::Inspect) {
        return Ok(cached.filter(|_| installer_size == 0));
    }
    let complete = cached.is_some() && installer_size == 0;
    #[cfg(target_os = "windows")]
    if super::direct_payload::uses_installer(update)
        && (!complete || matches!(mode, Preparation::Prefetch))
    {
        crate::managed_environment::updates::prefetch_release(&update.version);
    }
    if complete {
        return Ok(cached);
    }
    let fusion = super::download_transport::is_artifact(update.download_url.as_str());
    let Some(size) = ext.size.filter(|_| ext.sha256.is_some() && fusion) else {
        #[cfg(target_os = "windows")]
        if super::direct_payload::uses_installer(update) {
            return Err("Invalid installer release download metadata".into());
        }
        return legacy_download(task, update).await.map(Some);
    };
    let total = installer_size + if cached.is_some() { 0 } else { size };
    let transfer = super::download_transport::Transfer::new(task, update, total).await?;
    let app = package((task, update), &transfer, (cached, size));
    // 其中一个失败也让另一个完成验签落盘。重试时只补齐缺失的文件。
    #[cfg(target_os = "windows")]
    {
        let installer = super::direct_installer::prepare(task, &transfer, installer);
        let (bytes, ready) = tokio::join!(app, installer);
        ready?;
        bytes.map(Some)
    }
    #[cfg(not(target_os = "windows"))]
    app.await.map(Some)
}

async fn package(
    (task, update): (&Task, &Update),
    transfer: &super::download_transport::Transfer<'_>,
    (cached, size): (Option<Vec<u8>>, u64),
) -> Result<Vec<u8>, String> {
    if let Some(bytes) = cached {
        return Ok(bytes);
    }
    let bytes =
        super::range_download::download(transfer, update.download_url.as_str(), size).await?;
    desktop_cache::store(&task.app, update, &bytes).await?;
    Ok(bytes)
}

async fn legacy_download(task: &Task, update: &Update) -> Result<Vec<u8>, String> {
    state::set_download_target(&task.handle, &task.emitter(), update.version.clone());
    let progress = state::ProgressEmitter::new(task.handle.clone(), task.emitter());
    let bytes = super::download_policy::download(update, &progress).await?;
    desktop_cache::store(&task.app, update, &bytes).await?;
    Ok(bytes)
}

#[cfg(target_os = "windows")]
pub(super) fn finish_install(_task: &Task, _version: String) -> Result<(), String> {
    Err("NSIS updater returned without terminating the application".to_string())
}

#[cfg(not(target_os = "windows"))]
pub(super) fn finish_install(task: &Task, version: String) -> Result<(), String> {
    state::set_ready(
        &task.handle,
        &task.emitter(),
        Some(version),
        None,
        None,
        None,
    );
    Ok(())
}
