//! 用户级模型可用性与默认模型的读写命令。
//!
//! 设置存在 `app_metadata`（键见 `acp::model_availability::STORAGE_KEY`），
//! 桌面与服务器两种运行时共用同一份实现。
use sea_orm::DatabaseConnection;
use serde_json::{json, Value};
#[cfg(feature = "tauri-runtime")]
use tauri::State;

use crate::acp::model_availability::{self, ModelAvailability};
use crate::app_error::AppCommandError;
#[cfg(feature = "tauri-runtime")]
use crate::db::AppDatabase;
use crate::web::event_bridge::{emit_event, EventEmitter};

const CHANGED_EVENT: &str = "model-availability://changed";
// 读写都会更新进程缓存，旧查询不能在新设置保存后覆盖生图工具正在使用的值。
static SETTINGS_IO: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn payload(value: &ModelAvailability) -> Value {
    json!({
        "settings": value,
        "storageKey": model_availability::STORAGE_KEY,
    })
}

pub async fn get_core(conn: &DatabaseConnection) -> Result<Value, AppCommandError> {
    let _guard = SETTINGS_IO.lock().await;
    let value = model_availability::load(conn).await?;
    Ok(payload(&value))
}

pub async fn set_core(
    conn: &DatabaseConnection,
    emitter: &EventEmitter,
    settings: ModelAvailability,
) -> Result<Value, AppCommandError> {
    let _guard = SETTINGS_IO.lock().await;
    let value = model_availability::save(conn, settings).await?;
    emit_event(emitter, CHANGED_EVENT, &value);
    tracing::info!(
        chat = value.defaults.chat.is_some(),
        image = value.defaults.image.is_some(),
        video = value.defaults.video.is_some(),
        "[ModelAvailability] saved and broadcast model settings"
    );
    Ok(payload(&value))
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn iyw_model_availability_get(
    db: State<'_, AppDatabase>,
) -> Result<Value, AppCommandError> {
    get_core(&db.conn).await
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn iyw_model_availability_set(
    settings: ModelAvailability,
    db: State<'_, AppDatabase>,
    app: tauri::AppHandle,
) -> Result<Value, AppCommandError> {
    set_core(&db.conn, &EventEmitter::Tauri(app), settings).await
}
