use super::{cache_dir, index_path, write_lock, HistoryCacheIndex};
use crate::app_error::AppCommandError;
use crate::db::entities::conversation::{self, ConversationStatus};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QuerySelect};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Serialize)]
pub struct Space {
    work: Option<u64>,
    artifacts: Option<u64>,
    attachments: Option<u64>,
    cache: Vec<Cache>,
    cleared: u64,
}
#[derive(Serialize)]
struct Cache {
    id: i32,
    generation: String,
    bytes: u64,
}

pub async fn space_core(
    conn: &DatabaseConnection,
    generations: Vec<String>,
) -> Result<Space, AppCommandError> {
    let idle = conversation::Entity::find()
        .select_only()
        .column(conversation::Column::Id)
        .filter(conversation::Column::DeletedAt.is_null())
        .filter(conversation::Column::Status.ne(ConversationStatus::InProgress))
        .into_tuple::<i32>()
        .all(conn)
        .await
        .map_err(crate::db::error::DbError::from)?;
    tokio::task::spawn_blocking(move || {
        inspect(
            idle.into_iter().collect(),
            generations.into_iter().collect(),
        )
    })
    .await
    .map_err(|e| AppCommandError::task_execution_failed(e.to_string()))?
    .map_err(AppCommandError::io)
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn conversation_space(
    db: tauri::State<'_, crate::db::AppDatabase>,
    generations: Vec<String>,
) -> Result<Space, AppCommandError> {
    space_core(&db.conn, generations).await
}

fn inspect(idle: HashSet<i32>, requested: HashSet<String>) -> io::Result<Space> {
    let data = crate::system_skills::data_dir_from_env();
    let (cache, cleared) = inspect_cache(&idle, &requested)?;
    Ok(Space {
        cache,
        cleared,
        work: size(data.join("chat-sessions")).ok(),
        artifacts: size(crate::paths::iyw_claw_task_artifacts_root()).ok(),
        attachments: size(data.join("conversation-attachments")).ok(),
    })
}

fn linked(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        if m.file_attributes() & REPARSE_POINT != 0 {
            return true;
        }
    }
    m.is_symlink()
}
fn size(root: PathBuf) -> io::Result<u64> {
    let mut total = 0;
    if !root.try_exists()? {
        return Ok(0);
    }
    let mut stack = vec![root];
    while let Some(path) = stack.pop() {
        let meta = fs::symlink_metadata(&path)?;
        if linked(&meta) {
            continue;
        }
        if meta.is_file() {
            total += meta.len();
        }
        if meta.is_dir() {
            for entry in fs::read_dir(path)? {
                stack.push(entry?.path());
            }
        }
    }
    Ok(total)
}

fn inspect_cache(
    idle: &HashSet<i32>,
    requested: &HashSet<String>,
) -> io::Result<(Vec<Cache>, u64)> {
    let root = cache_dir();
    if !root.try_exists()? {
        return Ok((vec![], 0));
    }
    let lock_path = root.join(".write.lock");
    for path in [root.parent().unwrap(), &root, &lock_path] {
        if linked(&fs::symlink_metadata(path)?) {
            return Err(io::Error::other("Unexpected cache link"));
        }
    }
    let _guard = write_lock()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let lock = fs::OpenOptions::new().write(true).open(lock_path)?;
    lock.lock()?;
    let mut cache = Vec::new();
    let mut cleared = 0;
    for entry in fs::read_dir(&root)? {
        let name = entry?.file_name();
        let Some(id) = name
            .to_str()
            .and_then(|n| n.strip_suffix(".index.json"))
            .and_then(|s| s.parse::<i32>().ok())
        else {
            continue;
        };
        if !idle.contains(&id) || name != index_path(&root, id).file_name().unwrap() {
            continue;
        }
        let Some((item, files)) = verified(&root, id) else {
            continue;
        };
        if requested.contains(&item.generation) {
            for path in files {
                fs::remove_file(path)?;
            }
            fs::remove_dir(root.join(&item.generation))?;
            cleared += item.bytes;
        } else {
            cache.push(item);
        }
    }
    if !requested.is_empty() {
        tracing::info!(cleared, "[conversation-space] removed cached pages");
    }
    Ok((cache, cleared))
}

fn regular(path: &Path) -> Option<u64> {
    let m = fs::symlink_metadata(path).ok()?;
    (m.is_file() && !linked(&m)).then_some(m.len())
}
fn generation_matches(name: &str, id: i32) -> bool {
    let fields: Vec<_> = name.split('-').collect();
    fields.len() == 4
        && fields[0] == id.to_string()
        && fields[1].parse::<u32>().is_ok()
        && fields[2].parse::<u64>().is_ok()
        && fields[3].len() == 32
        && fields[3].bytes().all(|c| c.is_ascii_hexdigit())
}
// 只接受写入器发布的当前代，调用方提供的值永远不参与路径拼接。
fn verified(root: &Path, id: i32) -> Option<(Cache, Vec<PathBuf>)> {
    let path = index_path(root, id);
    let mut bytes = regular(&path)?;
    let index: HistoryCacheIndex = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
    let generation = index.directory;
    if !generation_matches(&generation, id) || index.pages.is_empty() {
        return None;
    }
    let dir = root.join(&generation);
    if linked(&fs::symlink_metadata(&dir).ok()?)
        || fs::read_dir(&dir).ok()?.count() != index.pages.len()
    {
        return None;
    }
    let mut files = vec![path];
    let mut seen = HashSet::new();
    for page in index.pages {
        if !seen.insert(page.start) {
            return None;
        }
        let file = dir.join(format!("{}.json", page.start));
        bytes += regular(&file)?;
        files.push(file);
    }
    Some((
        Cache {
            id,
            generation,
            bytes,
        },
        files,
    ))
}
