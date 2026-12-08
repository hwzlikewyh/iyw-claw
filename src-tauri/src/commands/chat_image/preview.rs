use std::io::Read;
use std::path::{Path, PathBuf};

use sea_orm::{ConnectionTrait, DbBackend, Statement};
use sha2::{Digest, Sha256};

use super::{effective_app_data_dir, inspect_input_image_mime, CHAT_IMAGE_INPUT_MAX_BYTES};
use crate::app_error::AppCommandError;
use crate::commands::chat_attachments::is_managed_chat_dir;

// 只返回当前对话中同一图片块记录的路径，不把用户本机路径写入历史或广播。
const LOOKUP: &str = "
    SELECT f.path AS folder, c.folder_id, c.agent_type, a.local_path
    FROM conversation c JOIN folder f ON f.id = c.folder_id
    LEFT JOIN (
        SELECT o.conversation_id, b.value ->> '$.local_path' AS local_path
        FROM agent_input_outbox o, json_each(o.payload_json, '$.blocks') b
        WHERE o.conversation_id = ?1 AND o.deleted_at IS NULL
          AND b.value ->> '$.type' = 'image' AND b.value ->> '$.uri' = ?2
          AND b.value ->> '$.local_path' IS NOT NULL
    ) a ON a.conversation_id = c.id
    WHERE c.id = ?1 AND c.deleted_at IS NULL AND f.deleted_at IS NULL";

struct AttachmentScope {
    roots: Vec<PathBuf>,
    recorded: Vec<PathBuf>,
}

async fn lookup(
    db: &crate::db::AppDatabase,
    data_dir: &Path,
    target: (i32, &str),
) -> Result<AttachmentScope, AppCommandError> {
    let (id, uri) = target;
    let rows = db
        .conn
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            LOOKUP,
            [id.into(), uri.into()],
        ))
        .await
        .map_err(database_error)?;
    let mut scope = AttachmentScope {
        roots: Vec::new(),
        recorded: Vec::new(),
    };
    if let Some(first) = rows.first() {
        let folder: String = first.try_get("", "folder").map_err(database_error)?;
        let folder_id: i32 = first.try_get("", "folder_id").map_err(database_error)?;
        let agent: String = first.try_get("", "agent_type").map_err(database_error)?;
        let folder = Path::new(&folder);
        if is_managed_chat_dir(data_dir, folder) {
            if let Ok(relative) = folder.strip_prefix(data_dir) {
                scope.roots.push(relative.join("attachments"));
            }
        }
        let project_root = Path::new("conversation-attachments");
        scope
            .roots
            .push(project_root.join(format!("conv-{folder_id}-{agent}-{id}")));
        scope
            .roots
            .push(project_root.join(format!("conversation-{id}")));
    }
    for row in rows {
        let path: Option<String> = row.try_get("", "local_path").map_err(database_error)?;
        if let Some(path) = path {
            scope.recorded.push(path.into());
        }
    }
    Ok(scope)
}

fn database_error(error: sea_orm::DbErr) -> AppCommandError {
    AppCommandError::database_error(error.to_string())
}

fn read_candidate(path: &Path, root: &Path, digest: Option<&str>) -> Option<Vec<u8>> {
    let path = path.canonicalize().ok()?;
    let relative = path.strip_prefix(root).ok()?;
    let id = relative.parent()?.file_name()?.to_str()?;
    if relative.components().count() != 2 || uuid::Uuid::parse_str(id).is_err() || !path.is_file() {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    let limit = CHAT_IMAGE_INPUT_MAX_BYTES as u64;
    if !metadata.is_file() || metadata.len() > limit {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() > CHAT_IMAGE_INPUT_MAX_BYTES || inspect_input_image_mime(&bytes).is_err() {
        return None;
    }
    if digest.is_some_and(|expected| format!("{:x}", Sha256::digest(&bytes)) != expected) {
        return None;
    }
    Some(bytes)
}

fn managed_digest(url: &reqwest::Url) -> Option<&str> {
    if url.scheme() != "https" || !url.host_str()?.ends_with(".volces.com") {
        return None;
    }
    let path = url.path().strip_prefix("/conversation-images/v1/")?;
    let (scope, file) = path.split_once('/')?;
    let (digest, extension) = file.rsplit_once('.')?;
    const SHA256_HEX_LENGTH: usize = 64;
    let hash = |s: &str| s.len() == SHA256_HEX_LENGTH && s.bytes().all(|b| b.is_ascii_hexdigit());
    (hash(scope) && hash(digest) && matches!(extension, "png" | "jpg" | "webp" | "gif"))
        .then_some(digest)
}

// 临时标签目录没有会话 ID，只读取回执精确关联且与原图摘要一致的文件。
fn read_draft_attachment(path: &Path, data_dir: &Path, digest: Option<&str>) -> Option<Vec<u8>> {
    let digest = digest?;
    let path = path.canonicalize().ok()?;
    let root = path.parent()?.parent()?;
    if root.parent()? != data_dir.join("conversation-attachments")
        || !root.file_name()?.to_str()?.starts_with("new-")
    {
        return None;
    }
    read_candidate(&path, root, Some(digest))
}

fn find_image(scope: AttachmentScope, data_dir: &Path, url: &reqwest::Url) -> Option<Vec<u8>> {
    let data_dir = data_dir.canonicalize().ok()?;
    let digest = managed_digest(url);
    let roots = scope
        .roots
        .into_iter()
        .map(|relative| data_dir.join(relative))
        .filter(|root| {
            root.canonicalize()
                .is_ok_and(|canonical| canonical == *root)
        })
        .collect::<Vec<_>>();
    for path in scope.recorded {
        if let Some(bytes) = roots
            .iter()
            .find_map(|root| read_candidate(&path, root, digest))
            .or_else(|| read_draft_attachment(&path, &data_dir, digest))
        {
            return Some(bytes);
        }
    }
    // 旧原生历史可能仅有带内容摘要的 URL，在该会话附件目录内按原图字节匹配。
    let digest = digest?;
    let extension = Path::new(url.path()).extension()?;
    for root in roots {
        let files = walkdir::WalkDir::new(&root).min_depth(2).max_depth(2);
        if let Some(bytes) = files
            .into_iter()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry.file_type().is_file() && entry.path().extension() == Some(extension)
            })
            .find_map(|entry| read_candidate(entry.path(), &root, Some(digest)))
        {
            return Some(bytes);
        }
    }
    None
}

#[tauri::command]
pub async fn read_chat_image_preview(
    app: tauri::AppHandle,
    db: tauri::State<'_, crate::db::AppDatabase>,
    conversation_id: i32,
    uri: String,
) -> Result<tauri::ipc::Response, AppCommandError> {
    let url = reqwest::Url::parse(&uri)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .ok_or_else(|| AppCommandError::invalid_input("Invalid image URL"))?;
    let data_dir = effective_app_data_dir(&app)?;
    let scope = lookup(&db, &data_dir, (conversation_id, &uri)).await?;
    let image = tokio::task::spawn_blocking(move || find_image(scope, &data_dir, &url))
        .await
        .map_err(|error| AppCommandError::task_execution_failed(error.to_string()))?;
    tracing::debug!(
        conversation_id,
        found = image.is_some(),
        "looked up local chat image"
    );
    Ok(tauri::ipc::Response::new(image.unwrap_or_default()))
}
