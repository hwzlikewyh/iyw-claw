#[cfg(feature = "tauri-runtime")]
use std::time::Duration;

use serde::{Deserialize, Serialize};
#[cfg(feature = "tauri-runtime")]
use tauri_plugin_updater::{Update, Updater, UpdaterExt};

#[cfg(feature = "tauri-runtime")]
use crate::app_error::AppCommandError;
use crate::update::preferences::{UpdateChannel, UpdatePreferences};

#[cfg(all(feature = "tauri-runtime", target_os = "windows"))]
#[path = "release_windows.rs"]
mod windows;

pub const UPDATE_BASE_URL_ENV: &str = "IYW_CLAW_UPDATE_BASE_URL";

#[cfg(debug_assertions)]
const DEFAULT_UPDATE_BASE_URL: &str = "http://127.0.0.1:6001";
#[cfg(not(debug_assertions))]
const DEFAULT_UPDATE_BASE_URL: &str = "https://gateway.iyw.cn/iyw-fusion-api";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckReason {
    Automatic,
    Manual,
}

impl CheckReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Manual => "manual",
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ReleaseExtensions {
    #[serde(default, alias = "minOsVersion")]
    pub min_os_version: String,
    #[serde(default, deserialize_with = "deserialize_artifact_limit")]
    pub max_artifact_bytes: Option<u64>,
    #[serde(default)]
    pub app_payload: Option<DirectArtifact>,
    #[serde(default)]
    pub bootstrapper: Option<DirectArtifact>,
    #[serde(default, alias = "releaseId")]
    pub release_id: Option<String>,
    #[serde(default)]
    pub channel: Option<UpdateChannel>,
    #[serde(default, alias = "updatePolicy")]
    pub update_policy: Option<UpdatePolicy>,
    #[serde(default, alias = "enforceAfter")]
    pub enforce_after: Option<String>,
    #[serde(default, alias = "rolloutPercent")]
    pub rollout_percent: Option<f64>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub sha256: Option<String>,
}

fn deserialize_artifact_limit<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    u64::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Deserialize)]
pub struct DirectArtifact {
    pub schema_version: u8,
    pub package_kind: String,
    pub artifact_id: String,
    pub release_id: String,
    pub target: String,
    pub arch: String,
    pub url: String,
    pub signature: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdatePolicy {
    Optional,
    Required,
}

impl UpdatePolicy {
    #[cfg(feature = "tauri-runtime")]
    fn as_str(self) -> &'static str {
        match self {
            Self::Optional => "optional",
            Self::Required => "required",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub version: String,
    pub body: String,
    pub date: Option<String>,
    pub release_id: Option<String>,
    pub channel: String,
    pub update_policy: String,
    pub enforce_after: Option<String>,
    pub rollout_percent: Option<f64>,
    pub size: Option<u64>,
    pub sha256: Option<String>,
}

#[cfg(feature = "tauri-runtime")]
pub struct DesktopUpdateRequest<'a> {
    pub app: &'a tauri::AppHandle,
    pub preferences: &'a UpdatePreferences,
    pub access_token: Option<&'a str>,
}

pub fn configured_base_url() -> String {
    std::env::var(UPDATE_BASE_URL_ENV)
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_UPDATE_BASE_URL.to_string())
}

pub fn endpoint(preferences: &UpdatePreferences, reason: CheckReason) -> String {
    let target = if cfg!(all(windows, target_vendor = "win7")) {
        crate::distribution_platform::TARGET
    } else {
        "{{target}}"
    };
    format!(
        "{}/app-updates/v1/tauri/check/{target}/{{{{arch}}}}/{{{{current_version}}}}?product={}&runtime=desktop&brandId={}&channel={}&reason={}",
        configured_base_url(),
        crate::brand::PRODUCT,
        crate::brand::id(),
        preferences.channel.as_str(),
        reason.as_str()
    )
}

#[cfg(feature = "tauri-runtime")]
pub fn desktop_updater(
    request: &DesktopUpdateRequest<'_>,
    reason: CheckReason,
) -> Result<Updater, AppCommandError> {
    let endpoint = endpoint(request.preferences, reason)
        .parse::<tauri::Url>()
        .map_err(|error| {
            AppCommandError::configuration_invalid("Invalid update endpoint")
                .with_detail(error.to_string())
        })?;
    let app = request.app.clone();
    let mut builder = request
        .app
        .updater_builder()
        .on_before_exit(move || {
            crate::desktop_shutdown::shutdown_blocking(
                &app,
                crate::desktop_shutdown::ShutdownReason::WindowsUpdate,
            );
            app.cleanup_before_exit();
        })
        .endpoints(vec![endpoint])
        .map_err(updater_error)?
        .header(
            "X-IYW-Installation-ID",
            &request.preferences.installation_id,
        )
        .map_err(updater_error)?;
    if let Some(version) = crate::system_compatibility::current_version()
        .map_err(|error| AppCommandError::configuration_invalid(&error))? {
        builder = builder.header("X-IYW-OS-Version", version).map_err(updater_error)?;
    }
    if let Some(access_token) = request.access_token {
        builder = builder
            .header("token", access_token)
            .map_err(updater_error)?;
    }
    // /S 放在 /D= 前；/R 和安装目录恢复继续由现有 SDK 与集成负责。
    #[cfg(target_os = "windows")]
    if request.preferences.silent_auto_update {
        builder = builder.installer_arg("/S");
    }
    #[cfg(target_os = "windows")]
    let builder = windows::retain_install_root(builder)?;
    builder
        .timeout(Duration::from_secs(20))
        .configure_client(|client| {
            client
                .connect_timeout(super::download_policy::CONNECT_TIMEOUT)
                .read_timeout(super::download_policy::READ_TIMEOUT)
        })
        .build()
        .map_err(updater_error)
}

#[cfg(feature = "tauri-runtime")]
pub async fn check_desktop_update(
    request: &DesktopUpdateRequest<'_>,
    reason: CheckReason,
) -> Result<Option<(AppUpdateInfo, Update)>, AppCommandError> {
    let Some(mut update) = desktop_updater(request, reason)?
        .check()
        .await
        .map_err(|error| match error {
            tauri_plugin_updater::Error::Reqwest(cause) if cause.is_timeout() => {
                AppCommandError::network("Application update check timed out")
            }
            other => updater_error(other),
        })?
    else {
        return Ok(None);
    };
    let extensions = validated_extensions(&update, request.preferences)?;
    // SDK 将检查与下载的 timeout 分开保存；大包显式使用独立总时限。
    update.timeout = Some(super::download_policy::TOTAL_TIMEOUT);
    #[cfg(target_os = "windows")]
    let update = super::direct_payload::select(update, &extensions)
        .map_err(|error| AppCommandError::configuration_invalid(error))?;
    let info = update_info(&update, &self::extensions(&update)?, request.preferences.channel);
    Ok(Some((info, update)))
}

#[cfg(feature = "tauri-runtime")]
pub fn extensions(update: &Update) -> Result<ReleaseExtensions, AppCommandError> {
    serde_json::from_value(update.raw_json.clone()).map_err(|error| {
        AppCommandError::configuration_invalid("Invalid application update metadata")
            .with_detail(error.to_string())
    })
}

#[cfg(feature = "tauri-runtime")]
fn validated_extensions(
    update: &Update,
    preferences: &UpdatePreferences,
) -> Result<ReleaseExtensions, AppCommandError> {
    let extensions = extensions(update)?;
    crate::system_compatibility::require_macos(&extensions.min_os_version)
        .map_err(|error| AppCommandError::configuration_invalid(&error))?;
    super::download_policy::validate_release(&extensions)
        .map_err(AppCommandError::configuration_invalid)?;
    if extensions
        .channel
        .is_some_and(|value| !super::promotion::accepts_channel(
            preferences, value.as_str(), extensions.release_id.as_deref()))
    {
        return Err(AppCommandError::configuration_invalid(
            "Application update channel does not match the request",
        ));
    }
    Ok(extensions)
}

#[cfg(feature = "tauri-runtime")]
pub fn update_info(
    update: &Update,
    ext: &ReleaseExtensions,
    fallback_channel: UpdateChannel,
) -> AppUpdateInfo {
    AppUpdateInfo {
        version: update.version.clone(),
        body: update.body.clone().unwrap_or_default(),
        date: update.date.as_ref().map(ToString::to_string),
        release_id: ext.release_id.clone(),
        channel: ext.channel.unwrap_or(fallback_channel).as_str().to_string(),
        update_policy: ext
            .update_policy
            .unwrap_or(UpdatePolicy::Optional)
            .as_str()
            .to_string(),
        enforce_after: ext.enforce_after.clone(),
        rollout_percent: ext.rollout_percent,
        size: ext.size,
        sha256: ext.sha256.clone(),
    }
}

#[cfg(feature = "tauri-runtime")]
pub(crate) fn updater_error(error: tauri_plugin_updater::Error) -> AppCommandError {
    AppCommandError::network("Application update request failed").with_detail(error.to_string())
}
