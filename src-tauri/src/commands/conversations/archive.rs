use crate::app_error::AppCommandError;
use crate::db::service::conversation_service::archive::{self, ArchiveRequest, ArchiveState};
use crate::web::event_bridge::EventEmitter;

#[tauri::command]
pub async fn conversation_archive(
    app: tauri::AppHandle,
    db: tauri::State<'_, crate::db::AppDatabase>,
    request: ArchiveRequest,
) -> Result<ArchiveState, AppCommandError> {
    Ok(archive::execute(&db.conn, &EventEmitter::Tauri(app), request).await?)
}
