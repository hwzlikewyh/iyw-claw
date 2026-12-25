use super::{download, library, models, upload, upload_models::*};
use crate::{app_error::AppCommandError, db::AppDatabase};

#[tauri::command]
pub async fn knowledge_library_folders(
    category: u8,
    db: tauri::State<'_, AppDatabase>,
) -> Result<library::LibraryFolders, AppCommandError> {
    library::folders(&db.conn, category).await
}

#[tauri::command]
pub async fn knowledge_library_folder_create(
    input: library::FolderCreate,
    db: tauri::State<'_, AppDatabase>,
) -> Result<models::Folder, AppCommandError> {
    library::create_folder(&db.conn, input).await
}

#[tauri::command]
pub async fn knowledge_library_files(
    input: library::LibraryQuery,
    db: tauri::State<'_, AppDatabase>,
) -> Result<library::LibraryFiles, AppCommandError> {
    library::files(&db.conn, input).await
}

#[tauri::command]
pub async fn knowledge_library_download(
    window: tauri::Window,
    input: download::Download,
    suggested_name: String,
) -> Result<bool, AppCommandError> {
    use tauri_plugin_dialog::DialogExt;

    input.sources()?;
    if suggested_name.is_empty() || suggested_name.contains(['/', '\\', ':', '\0']) {
        return Err(AppCommandError::invalid_input("保存文件名无效"));
    }
    let (send, receive) = tokio::sync::oneshot::channel();
    window
        .dialog()
        .file()
        .set_parent(&window)
        .set_file_name(suggested_name)
        .save_file(move |path| {
            let _ = send.send(path);
        });
    let Some(path) = receive
        .await
        .map_err(|_| AppCommandError::task_execution_failed("无法选择保存位置"))?
    else {
        return Ok(false);
    };
    let target = path
        .into_path()
        .map_err(|_| AppCommandError::invalid_input("保存位置无效"))?;
    require_download_scope(&window, &input.scope).await?;
    let temporary = download::stage(&input, &target).await?;
    require_download_scope(&window, &input.scope).await?;
    temporary
        .persist(target)
        .map_err(|error| AppCommandError::io(error.error))?;
    tracing::info!("[knowledge] file saved on desktop");
    Ok(true)
}

async fn require_download_scope(
    window: &tauri::Window,
    scope: &str,
) -> Result<(), AppCommandError> {
    use crate::commands::remote_proxy::remote_http_call;
    use tauri::Manager;

    let db = window.state::<AppDatabase>();
    let Some(id) = window.label().strip_prefix("remote-workspace-") else {
        return library::require_scope(&db.conn, scope).await;
    };
    // 空会话的知识库选择只返回当前账号范围，无需重新加载文件列表。
    let selection = remote_http_call(
        db,
        window.state(),
        id.parse()
            .map_err(|_| AppCommandError::invalid_input("远程工作区无效"))?,
        "knowledge_selection_get".into(),
        None,
        None,
    )
    .await?;
    if scope.is_empty() || selection["scope"].as_str() != Some(scope) {
        return Err(AppCommandError::permission_denied(
            "账号或企业空间已变更，请重新打开知识库",
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn knowledge_library_refresh(
    input: library::RefreshFiles,
    db: tauri::State<'_, AppDatabase>,
) -> Result<library::RefreshedFiles, AppCommandError> {
    library::refresh(&db.conn, input).await
}

#[tauri::command]
pub async fn knowledge_library_file_update(
    input: library::FileMutation,
    db: tauri::State<'_, AppDatabase>,
) -> Result<(), AppCommandError> {
    library::update_file(&db.conn, input).await
}

#[tauri::command]
pub async fn knowledge_library_file_delete(
    input: library::FileMutation,
    db: tauri::State<'_, AppDatabase>,
) -> Result<(), AppCommandError> {
    library::delete_file(&db.conn, input).await
}

#[tauri::command]
pub async fn knowledge_library_points(
    input: library::PointsQuery,
    db: tauri::State<'_, AppDatabase>,
) -> Result<serde_json::Value, AppCommandError> {
    library::points(&db.conn, input).await
}

#[tauri::command]
pub async fn knowledge_library_point_create(
    input: library::PointMutation,
    db: tauri::State<'_, AppDatabase>,
) -> Result<(), AppCommandError> {
    library::create_point(&db.conn, input).await
}

#[tauri::command]
pub async fn knowledge_library_point_update(
    input: library::PointMutation,
    db: tauri::State<'_, AppDatabase>,
) -> Result<(), AppCommandError> {
    library::update_point(&db.conn, input).await
}

#[tauri::command]
pub async fn knowledge_library_point_delete(
    input: library::PointMutation,
    db: tauri::State<'_, AppDatabase>,
) -> Result<(), AppCommandError> {
    library::delete_point(&db.conn, input).await
}

#[tauri::command]
pub async fn knowledge_upload_begin(
    input: BeginUpload,
    db: tauri::State<'_, AppDatabase>,
) -> Result<UploadStatus, AppCommandError> {
    upload::begin(&db.conn, input).await
}

#[tauri::command]
pub async fn knowledge_upload_append(
    input: AppendUpload,
    db: tauri::State<'_, AppDatabase>,
) -> Result<UploadStatus, AppCommandError> {
    upload::append(&db.conn, input).await
}

#[tauri::command]
pub async fn knowledge_upload_start(
    input: UploadRef,
    db: tauri::State<'_, AppDatabase>,
) -> Result<UploadStatus, AppCommandError> {
    upload::start(&db.conn, input).await
}

#[tauri::command]
pub async fn knowledge_upload_status(
    input: UploadRef,
    db: tauri::State<'_, AppDatabase>,
) -> Result<UploadStatus, AppCommandError> {
    upload::status(&db.conn, input).await
}

#[tauri::command]
pub async fn knowledge_upload_abort(
    input: UploadRef,
    db: tauri::State<'_, AppDatabase>,
) -> Result<(), AppCommandError> {
    upload::abort(&db.conn, input).await
}
