//! Weixin iLink 会话陈旧（-14）状态跟踪。
//!
//! iLink 的 `-14` 不等同于登录失效：官方会话守卫把它当作“暂时陈旧”，
//! 暂停后用同一 token 重试；只有连续失败超过窗口才判定会话过期。
//! 首次 `-14` 的时间持久化到 app_metadata，进程重启不会重置窗口。
//! 任意一次成功响应都会清理标记，恢复后下一轮从零开始计时。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use crate::db::service::app_metadata_service;

use super::DatabaseConnection;

/// 连续 `-14` 超过该窗口才判定会话过期。
pub(super) const STALE_WINDOW: Duration = Duration::from_secs(60 * 60);
/// 陈旧窗口内用原 token 重试的间隔。
pub(super) const STALE_RETRY: Duration = Duration::from_secs(10);
/// 判定过期后的重试间隔，等待重新扫码或服务端恢复。
pub(super) const EXPIRED_RETRY: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SessionStale {
    /// 仍在窗口内：继续用原 token 重试，不要求重新扫码。
    Stale,
    /// 连续 `-14` 超过窗口：判定会话过期，需要重新授权。
    Expired,
}

#[derive(Deserialize, Serialize)]
struct StaleState {
    auth_fingerprint: String,
    first_seen: i64,
}

#[derive(Clone)]
pub(super) struct SessionGuard {
    database: DatabaseConnection,
    channel_id: i32,
    auth_fingerprint: String,
    first_seen: Arc<Mutex<Option<i64>>>,
    cleared: Arc<AtomicBool>,
}

impl SessionGuard {
    pub(super) fn new(database: DatabaseConnection, channel_id: i32, token: &str) -> Self {
        Self {
            database,
            channel_id,
            auth_fingerprint: token_fingerprint(token),
            first_seen: Arc::new(Mutex::new(None)),
            cleared: Arc::new(AtomicBool::new(false)),
        }
    }

    /// 记录一次 `-14`。窗口内返回 [`SessionStale::Stale`]；超过窗口时清理
    /// 标记并返回 [`SessionStale::Expired`]。
    pub(super) async fn note_stale(&self) -> SessionStale {
        let now = now_secs();
        let key = state_key(self.channel_id);
        let persisted = app_metadata_service::get_value(&self.database, &key)
            .await
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str::<StaleState>(&raw).ok())
            .filter(|state| state.auth_fingerprint == self.auth_fingerprint)
            .map(|state| state.first_seen);
        let mut memory = self.first_seen.lock().await;
        let first_seen = persisted.or(*memory).unwrap_or(now);
        let elapsed = now.saturating_sub(first_seen).max(0) as u64;
        if elapsed >= STALE_WINDOW.as_secs() {
            *memory = None;
            self.cleared.store(true, Ordering::Release);
            if let Err(error) = app_metadata_service::upsert_value(&self.database, &key, "").await {
                tracing::warn!(
                    channel_id = self.channel_id,
                    error = %error,
                    "[Weixin] failed to clear stale session marker"
                );
            }
            return SessionStale::Expired;
        }
        *memory = Some(first_seen);
        self.cleared.store(false, Ordering::Release);
        if persisted.is_none() {
            let value = serde_json::to_string(&StaleState {
                auth_fingerprint: self.auth_fingerprint.clone(),
                first_seen,
            })
            .unwrap_or_default();
            if let Err(error) =
                app_metadata_service::upsert_value(&self.database, &key, &value).await
            {
                tracing::warn!(
                    channel_id = self.channel_id,
                    error = %error,
                    "[Weixin] failed to persist stale session marker"
                );
            }
        }
        SessionStale::Stale
    }

    /// 任意一次成功请求证明会话可用，清理陈旧标记。
    pub(super) async fn clear(&self) {
        let mut memory = self.first_seen.lock().await;
        let had_memory = memory.take().is_some();
        if !had_memory && self.cleared.swap(true, Ordering::AcqRel) {
            return;
        }
        let key = state_key(self.channel_id);
        let had_persisted = app_metadata_service::get_value(&self.database, &key)
            .await
            .ok()
            .flatten()
            .is_some_and(|raw| !raw.is_empty());
        if (had_memory || had_persisted)
            && app_metadata_service::upsert_value(&self.database, &key, "")
                .await
                .is_err()
        {
            tracing::warn!(
                channel_id = self.channel_id,
                "[Weixin] failed to clear stale session marker"
            );
        }
    }
}

fn state_key(channel_id: i32) -> String {
    format!("chat_channel_weixin_session_stale:{channel_id}")
}

fn token_fingerprint(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    format!("{:x}", digest)
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}
