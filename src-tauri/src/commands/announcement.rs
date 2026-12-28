//! 客户端公告：从 iyw-fusion-api 拉取已发布公告，本地已读/今日不再提示状态存 app_metadata。

use std::collections::HashMap;
use std::time::Duration;

use chrono::Local;
use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(feature = "tauri-runtime")]
use tauri::State;

use super::iyw_account::iyw_account_access_token_core;
use crate::app_error::AppCommandError;
use crate::db::service::app_metadata_service;
#[cfg(feature = "tauri-runtime")]
use crate::db::AppDatabase;

const STATE_KEY: &str = "iyw_announcements_state";
// 自动提醒和公告列表可从不同窗口同时关闭，串行合并写入防止覆盖另一边的已读状态。
static STATE_WRITE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnouncementItem {
    /// 雪花 ID 以字符串下发，避免 JS 精度丢失。
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    pub content: String,
    #[serde(default = "default_content_format")]
    pub content_format: String,
    #[serde(default = "default_level")]
    pub level: String,
    #[serde(default)]
    pub sort_order: i64,
    pub publish_at: String,
    #[serde(default)]
    pub expire_at: Option<String>,
}

fn default_content_format() -> String {
    "plain".to_string()
}

fn default_level() -> String {
    "info".to_string()
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnouncementState {
    /// 已读公告 ID -> 阅读时间（unix 秒）。
    #[serde(default)]
    pub read: HashMap<String, i64>,
    /// 今日不再提示：公告 ID -> 抑制日期（YYYY-MM-DD，本地时区）。
    #[serde(default)]
    pub dismissed: HashMap<String, String>,
}

async fn load_state(conn: &DatabaseConnection) -> Result<AnnouncementState, AppCommandError> {
    let raw = app_metadata_service::get_value(conn, STATE_KEY)
        .await
        .map_err(AppCommandError::from)?;
    match raw {
        Some(json) => serde_json::from_str(&json)
            .map_err(|e| AppCommandError::invalid_input(e.to_string())),
        None => Ok(AnnouncementState::default()),
    }
}

async fn save_state(
    conn: &DatabaseConnection,
    state: &AnnouncementState,
) -> Result<(), AppCommandError> {
    let json = serde_json::to_string(state)
        .map_err(|e| AppCommandError::invalid_input(e.to_string()))?;
    app_metadata_service::upsert_value(conn, STATE_KEY, &json)
        .await
        .map_err(AppCommandError::from)?;
    Ok(())
}

fn http_client() -> Result<reqwest::Client, AppCommandError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("iyw-claw")
        .build()
        .map_err(|error| {
            AppCommandError::network("Unable to initialize announcement client")
                .with_detail(error.without_url().to_string())
        })
}

fn gateway_announcements_url() -> String {
    let base = std::env::var("IYW_CLAW_MODEL_GATEWAY_BASE_URL")
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| crate::acp::provider_overlay::MODEL_GATEWAY_BASE_URL.to_string());
    format!("{base}/announcements")
}

/// 拉取当前对客户端可见的公告列表（服务端已按发布时间/状态过滤）。
pub async fn iyw_announcements_list_core(
    conn: &DatabaseConnection,
) -> Result<Vec<AnnouncementItem>, AppCommandError> {
    let token = iyw_account_access_token_core(conn)
        .await?
        .ok_or_else(|| AppCommandError::authentication_failed("Sign in to iyw-claw first"))?;
    let response = http_client()?
        .get(gateway_announcements_url())
        .header("token", token.expose())
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|error| {
            AppCommandError::network("Failed to fetch announcements")
                .with_detail(error.without_url().to_string())
        })?;
    if !response.status().is_success() {
        return Err(AppCommandError::network("Announcement request failed")
            .with_detail(response.status().to_string()));
    }
    let payload: Value = response.json().await.map_err(|error| {
        AppCommandError::network("Announcement response was invalid")
            .with_detail(error.without_url().to_string())
    })?;
    decode_announcements(payload)
}

fn decode_announcements(mut payload: Value) -> Result<Vec<AnnouncementItem>, AppCommandError> {
    const FUSION_SUCCESS: i64 = 1;
    if payload
        .get("code")
        .is_some_and(|code| code.as_i64() != Some(FUSION_SUCCESS))
    {
        if payload.pointer("/data/errorCode").and_then(Value::as_str)
            == Some("authentication_failed")
        {
            return Err(AppCommandError::authentication_failed(
                "Sign in to view announcements",
            ));
        }
        return Err(AppCommandError::network("Announcement request failed"));
    }
    // Fusion 返回 data.items，同时兼容直接返回 items 的旧响应。
    let items_value = if payload.pointer("/data/items").is_some() {
        payload.pointer_mut("/data/items")
    } else {
        payload.get_mut("items")
    }
        .map(Value::take)
        .ok_or_else(|| AppCommandError::network("Announcement response is missing items"))?;
    serde_json::from_value(items_value).map_err(|e| {
        AppCommandError::network("Announcement payload decode failed").with_detail(e.to_string())
    })
}

pub async fn iyw_announcements_state_get_core(
    conn: &DatabaseConnection,
) -> Result<AnnouncementState, AppCommandError> {
    load_state(conn).await
}

/// 标记公告为已读。
pub async fn iyw_announcements_mark_read_core(
    conn: &DatabaseConnection,
    ids: Vec<String>,
) -> Result<(), AppCommandError> {
    let _writer = STATE_WRITE.lock().await;
    let mut state = load_state(conn).await?;
    let now = chrono::Utc::now().timestamp();
    for id in ids {
        let id = id.trim();
        if !id.is_empty() {
            state.read.insert(id.to_string(), now);
        }
    }
    save_state(conn, &state).await
}

/// 今日不再提示：记录抑制日期为本地今天；明天自动恢复。
pub async fn iyw_announcements_dismiss_today_core(
    conn: &DatabaseConnection,
    id: String,
) -> Result<(), AppCommandError> {
    let id = id.trim();
    if id.is_empty() {
        return Err(AppCommandError::invalid_input("announcement id is required"));
    }
    let _writer = STATE_WRITE.lock().await;
    let mut state = load_state(conn).await?;
    let today = Local::now().date_naive().format("%Y-%m-%d").to_string();
    state.dismissed.insert(id.to_string(), today);
    save_state(conn, &state).await
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn iyw_announcements_list(
    db: tauri::State<'_, AppDatabase>,
) -> Result<Vec<AnnouncementItem>, AppCommandError> {
    iyw_announcements_list_core(&db.conn).await
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn iyw_announcements_state_get(
    db: tauri::State<'_, AppDatabase>,
) -> Result<AnnouncementState, AppCommandError> {
    iyw_announcements_state_get_core(&db.conn).await
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn iyw_announcements_mark_read(
    ids: Vec<String>,
    db: tauri::State<'_, AppDatabase>,
) -> Result<(), AppCommandError> {
    iyw_announcements_mark_read_core(&db.conn, ids).await
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn iyw_announcements_dismiss_today(
    id: String,
    db: tauri::State<'_, AppDatabase>,
) -> Result<(), AppCommandError> {
    iyw_announcements_dismiss_today_core(&db.conn, id).await
}
