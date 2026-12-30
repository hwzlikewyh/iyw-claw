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

fn payload(value: &ModelAvailability) -> Value {
    json!({
        "settings": value,
        "storageKey": model_availability::STORAGE_KEY,
    })
}

pub async fn get_core(conn: &DatabaseConnection) -> Result<Value, AppCommandError> {
    let value = model_availability::load(conn).await?;
    Ok(payload(&value))
}

pub async fn set_core(
    conn: &DatabaseConnection,
    settings: ModelAvailability,
) -> Result<Value, AppCommandError> {
    let value = model_availability::save(conn, settings).await?;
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
) -> Result<Value, AppCommandError> {
    set_core(&db.conn, settings).await
}
