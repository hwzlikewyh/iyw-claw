use crate::update::state::{
    AppUpdateLifecycle, AppUpdateState, AppUpdateStateHandle, APP_UPDATE_STATE_CHANNEL,
};
use crate::web::event_bridge::{emit_event, EventEmitter};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub version: String,
    pub release_id: Option<String>,
    pub channel: String,
}

/// Atomically capture and claim the exact desktop offer that the user accepted.
/// Offer metadata stays in the snapshot so required updates remain enforceable.
pub fn try_begin(
    handle: &AppUpdateStateHandle,
    emitter: &EventEmitter,
    force: bool,
) -> (bool, AppUpdateState, Option<Identity>) {
    let (snapshot, offer) = {
        let mut state = handle.write().unwrap_or_else(|error| error.into_inner());
        let force_waiting = force && state.status == AppUpdateLifecycle::WaitingForTasks;
        if !force_waiting
            && !matches!(
                state.status,
                AppUpdateLifecycle::Available
                    | AppUpdateLifecycle::ReadyToInstall
                    | AppUpdateLifecycle::Error
            )
        {
            return (false, state.clone(), None);
        }
        let (Some(version), Some(channel)) = (state.version.clone(), state.channel.clone()) else {
            return (false, state.clone(), None);
        };
        let offer = Identity {
            version,
            release_id: state.release_id.clone(),
            channel,
        };
        state.seq += 1;
        state.status = if force_waiting || state.status == AppUpdateLifecycle::ReadyToInstall {
            AppUpdateLifecycle::Installing
        } else {
            AppUpdateLifecycle::Downloading
        };
        state.downloaded = Some(0);
        state.total = None;
        state.error = None;
        state.waiting_id = None;
        state.blocked_reason = None;
        (state.clone(), offer)
    };
    emit_event(emitter, APP_UPDATE_STATE_CHANNEL, &snapshot);
    (true, snapshot, Some(offer))
}

pub fn is_current_optional(handle: &AppUpdateStateHandle, version: &str) -> bool {
    let state = handle.read().unwrap_or_else(|error| error.into_inner());
    matches!(
        state.status,
        AppUpdateLifecycle::Available | AppUpdateLifecycle::ReadyToInstall
    ) && state.update_policy.as_deref() == Some("optional")
        && state.version.as_deref() == Some(version)
}

/// 空闲安装只领取刚验证过的完整缓存，不从错误状态隐式重试。
#[cfg(feature = "tauri-runtime")]
pub fn try_begin_prepared(
    handle: &AppUpdateStateHandle,
    emitter: &EventEmitter,
    expected: &Identity,
) -> bool {
    let snapshot = {
        let mut state = handle.write().unwrap_or_else(|error| error.into_inner());
        if state.status != AppUpdateLifecycle::ReadyToInstall
            || state.version.as_deref() != Some(expected.version.as_str())
            || state.channel.as_deref() != Some(expected.channel.as_str())
            || state.release_id != expected.release_id
        {
            return false;
        }
        state.seq += 1;
        state.status = AppUpdateLifecycle::Installing;
        state.error = None;
        state.clone()
    };
    emit_event(emitter, APP_UPDATE_STATE_CHANNEL, &snapshot);
    true
}

#[cfg(feature = "tauri-runtime")]
pub fn fail_prepared(task: &super::desktop::Task, expected_seq: u64, error: String) {
    tracing::warn!(%error, "[app-update] silent update preparation failed");
    let snapshot = {
        let mut state = task
            .handle
            .write()
            .unwrap_or_else(|error| error.into_inner());
        if state.seq != expected_seq
            || !matches!(
                state.status,
                AppUpdateLifecycle::ReadyToInstall | AppUpdateLifecycle::ReadyToRestart
            )
        {
            return;
        }
        state.seq += 1;
        state.status = AppUpdateLifecycle::Error;
        state.error = Some(error);
        state.clone()
    };
    emit_event(&task.emitter(), APP_UPDATE_STATE_CHANNEL, &snapshot);
}

/// 自动下载只能领取刚检查到的同一个发布，避免覆盖其他窗口的操作。
pub fn try_prefetch(
    handle: &AppUpdateStateHandle,
    emitter: &EventEmitter,
    expected: &Identity,
) -> bool {
    let snapshot = {
        let mut state = handle.write().unwrap_or_else(|error| error.into_inner());
        if state.status != AppUpdateLifecycle::Available
            || state.version.as_deref() != Some(expected.version.as_str())
            || state.channel.as_deref() != Some(expected.channel.as_str())
            || state.release_id != expected.release_id
        {
            return false;
        }
        state.seq += 1;
        state.status = AppUpdateLifecycle::Downloading;
        state.downloaded = Some(0);
        state.total = None;
        state.error = None;
        state.clone()
    };
    emit_event(emitter, APP_UPDATE_STATE_CHANNEL, &snapshot);
    true
}

pub fn set_downloaded(handle: &AppUpdateStateHandle, emitter: &EventEmitter) {
    let snapshot = {
        let mut state = handle.write().unwrap_or_else(|error| error.into_inner());
        state.seq += 1;
        state.status = AppUpdateLifecycle::ReadyToInstall;
        state.downloaded = None;
        state.total = None;
        state.error = None;
        state.clone()
    };
    emit_event(emitter, APP_UPDATE_STATE_CHANNEL, &snapshot);
}

#[cfg(feature = "tauri-runtime")]
pub fn validate_checked_update(
    update: &tauri_plugin_updater::Update,
    extensions: &crate::update::release::ReleaseExtensions,
    expected: &Identity,
) -> Result<(), String> {
    let channel = extensions
        .channel
        .map(|value| value.as_str())
        .unwrap_or(expected.channel.as_str());
    if update.version != expected.version
        || extensions.release_id.as_deref() != expected.release_id.as_deref()
        || (channel != expected.channel && !(expected.channel == "beta" && channel == "stable"))
    {
        return Err("The available update changed before installation; check again".to_string());
    }
    Ok(())
}
