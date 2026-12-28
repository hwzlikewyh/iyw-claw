//! GPUI 与桌面更新共用发布源、通道偏好及平台和发布身份校验。
use super::{
    download_policy,
    preferences::{self, UpdatePreferences},
    promotion,
    release::{self, CheckReason, ReleaseExtensions, UpdatePolicy},
};
use crate::app_state::AppState;
use serde::Deserialize;
use std::time::Duration;

const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const MANIFEST_LIMIT: usize = 1024 * 1024;

#[derive(Clone, Deserialize)]
pub struct Release {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default, alias = "pubDate")]
    pub pub_date: Option<String>,
    #[serde(flatten)]
    pub metadata: ReleaseExtensions,
}

impl Release {
    pub fn required(&self) -> bool {
        self.metadata.update_policy == Some(UpdatePolicy::Required)
    }

    pub fn same_release(&self, other: &Self) -> bool {
        self.version == other.version
            && self.metadata.release_id == other.metadata.release_id
            && self.metadata.channel == other.metadata.channel
            && self.metadata.bootstrapper == other.metadata.bootstrapper
            && self.metadata.app_payload == other.metadata.app_payload
    }

    pub fn installer(&self) -> Option<&release::DirectArtifact> {
        #[cfg(windows)]
        {
            let item = self.metadata.bootstrapper.as_ref()?;
            let id = self.metadata.release_id.as_deref()?;
            super::direct_payload::validate(item, id, "bootstrapper").ok()?;
            if let Some(package) = &self.metadata.app_payload {
                super::direct_payload::validate(package, id, "app_payload_zip").ok()?;
            }
            let limit = download_policy::installer_limit(self.metadata.max_artifact_bytes).ok()?;
            download_policy::validate_size(item.size, limit).ok()?;
            Some(item)
        }
        #[cfg(not(windows))]
        None
    }
}

pub async fn settings(state: &AppState) -> Result<UpdatePreferences, String> {
    let db = &state.db.conn;
    let prefs = preferences::load(db)
        .await
        .map_err(|error| error.to_string())?;
    Ok(promotion::synchronize(db, prefs).await)
}

pub async fn check(
    state: &AppState,
    prefs: &UpdatePreferences,
    reason: CheckReason,
) -> Result<Option<Release>, String> {
    let db = &state.db.conn;
    let update = match lookup(prefs, reason).await {
        Ok(value) => value,
        Err(error) => {
            if let Err(failure) = preferences::record_check_failure(db, prefs.channel).await {
                tracing::warn!(code = ?failure.code, "[gpui-update] failed to save check failure");
            }
            return Err(error);
        }
    };
    let id = update
        .as_ref()
        .and_then(|value| value.metadata.release_id.clone());
    let (current, applies) = preferences::record_check_success(db, prefs.channel, id)
        .await
        .map_err(|error| error.to_string())?;
    Ok(update.filter(|value| {
        applies
            && (reason == CheckReason::Manual
                || !current.suppresses(&value.version, value.required()))
    }))
}

pub async fn lookup(
    prefs: &UpdatePreferences,
    reason: CheckReason,
) -> Result<Option<Release>, String> {
    let client = reqwest::Client::builder()
        .timeout(CHECK_TIMEOUT)
        .connect_timeout(download_policy::CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "无法初始化应用更新客户端")?;
    let mut request = client
        .get(endpoint(prefs, reason))
        .header("X-IYW-Installation-ID", &prefs.installation_id);
    if let Some(os) = crate::system_compatibility::current_version()? {
        request = request.header("X-IYW-OS-Version", os);
    }
    let mut response = request.send().await.map_err(|_| "无法连接更新源")?;
    if response.status() == reqwest::StatusCode::NO_CONTENT {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(format!("更新检查失败，HTTP {}", response.status().as_u16()));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "读取更新信息失败")? {
        if chunk.len() > MANIFEST_LIMIT.saturating_sub(bytes.len()) {
            return Err("更新信息过大".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    parse(prefs, &bytes)
}

fn endpoint(prefs: &UpdatePreferences, reason: CheckReason) -> String {
    let os = if cfg!(target_os = "macos") {
        "darwin"
    } else {
        std::env::consts::OS
    };
    let arch = if cfg!(target_arch = "x86") {
        "i686"
    } else {
        std::env::consts::ARCH
    };
    release::endpoint(prefs, reason)
        .replace("{{target}}", os)
        .replace("{{arch}}", arch)
        .replace("{{current_version}}", env!("CARGO_PKG_VERSION"))
}

fn parse(prefs: &UpdatePreferences, bytes: &[u8]) -> Result<Option<Release>, String> {
    let mut value: Release = serde_json::from_slice(bytes).map_err(|_| "更新信息格式无效")?;
    let remote = semver::Version::parse(value.version.trim().trim_start_matches(['v', 'V']))
        .map_err(|_| "发布版本号无效")?;
    let local = semver::Version::parse(env!("CARGO_PKG_VERSION")).map_err(|_| "当前版本号无效")?;
    if remote <= local {
        return Ok(None);
    }
    value.version = remote.to_string();
    let metadata = &value.metadata;
    crate::system_compatibility::require_macos(&metadata.min_os_version)?;
    download_policy::validate_release(metadata)?;
    if let Some(channel) = metadata.channel {
        if !promotion::accepts_channel(prefs, channel.as_str(), metadata.release_id.as_deref()) {
            return Err("更新通道与当前设置不匹配".into());
        }
    } else if metadata.bootstrapper.is_some() || metadata.app_payload.is_some() {
        return Err("缺少安装程序的发布通道".into());
    }
    Ok(Some(value))
}

/// 与 Tauri 安装前检查相同，等待用户交互、自动化与终端结束。
pub async fn blocker(state: &AppState, idle: Duration) -> Result<Option<&'static str>, String> {
    if !state.connection_manager.is_globally_idle(idle).await
        || state.connection_manager.has_active_agent_operations().await
    {
        return Ok(Some("agent_operation_active"));
    }
    if !crate::db::service::automation_service::list_active_runs(&state.db.conn)
        .await
        .map_err(|error| error.to_string())?
        .is_empty()
    {
        return Ok(Some("automation_active"));
    }
    if !state
        .terminal_manager
        .list_with_exit_check(Some(&state.emitter))
        .is_empty()
    {
        return Ok(Some("terminal_open"));
    }
    Ok(None)
}

pub async fn recover(state: &AppState) -> Result<(), String> {
    if !super::runtime::desktop_host() {
        return Err("仅桌面工作台支持更新后恢复".into());
    }
    if !super::recovery_store::pending()? {
        return Ok(());
    }
    crate::commands::startup_resources::wait()
        .await
        .map_err(|error| error.to_string())?;
    super::task_recovery::recover(&state.into()).await;
    let latest = super::state::snapshot(&state.update_state);
    match latest.recovery_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

pub struct RestartGuard {
    _storage: Option<crate::acp::agent_storage_work::AgentStorageMigrationGuard>,
    _writer: Option<Box<dyn Send>>,
    _operation: tokio::sync::OwnedMutexGuard<()>,
    _claim: crate::acp::manager::RelaunchClaim,
}

pub const OFFER_CHANGED: &str = "update_offer_changed";

async fn recheck_preferences(
    state: &AppState,
    release: &Release,
    silent: bool,
) -> Result<(), String> {
    let prefs = preferences::load(&state.db.conn)
        .await
        .map_err(|e| e.to_string())?;
    let meta = &release.metadata;
    let channel = meta.channel.ok_or(OFFER_CHANGED)?.as_str();
    if !promotion::accepts_channel(&prefs, channel, meta.release_id.as_deref())
        || (silent && prefs.suppresses(&release.version, release.required()))
    {
        return Err(OFFER_CHANGED.into());
    }
    if silent && (!prefs.auto_check || !prefs.silent_auto_update) {
        return Err("update_blocked:disabled".into());
    }
    Ok(())
}

pub async fn claim_restart(
    state: &AppState,
    release: &Release,
    (force, silent): (bool, bool),
) -> Result<RestartGuard, String> {
    if !super::runtime::desktop_host() {
        return Err("只能从桌面工作台更新".into());
    }
    let operation = state
        .system_op_lock
        .clone()
        .try_lock_owned()
        .map_err(|_| "已有系统操作正在执行")?;
    recheck_preferences(state, release, silent).await?;
    let (storage, writer) = if silent {
        let storage = crate::acp::agent_storage_work::try_begin_agent_storage_migration()
            .ok_or("update_blocked:agent_operation_active")?;
        let writer = crate::acp::version_center::acquire_writer_lock(&state.data_dir)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("update_blocked:agent_operation_active")?;
        (Some(storage), Some(Box::new(writer) as Box<dyn Send>))
    } else {
        (None, None)
    };
    let claim = if force && !silent {
        super::task_recovery::pause_for_update(&state.into()).await?
    } else {
        let guard = state
            .connection_manager
            .claim_relaunch()
            .await
            .map_err(|_| "update_blocked:agent_operation_active")?;
        const SILENT_IDLE: Duration = Duration::from_secs(5 * 60);
        let idle = if silent { SILENT_IDLE } else { Duration::ZERO };
        if let Some(reason) = blocker(state, idle).await? {
            return Err(format!("update_blocked:{reason}"));
        }
        guard
    };
    Ok(RestartGuard {
        _storage: storage,
        _writer: writer,
        _operation: operation,
        _claim: claim,
    })
}
