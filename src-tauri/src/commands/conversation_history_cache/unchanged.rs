use super::{DbConversationDetail, HistoryCacheIndex};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};
use std::ffi::OsString;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

// 与历史目录保留上限一致。只保存指纹、索引和分页元数据，避免驻留第二份正文。
const LIMIT: usize = 64;
const MAX_PAGES: usize = 512;
type Files = BTreeMap<OsString, (u64, SystemTime)>;

struct Saved {
    id: i32,
    index: HistoryCacheIndex,
    digest: [u8; 32],
    files: Files,
}

fn recent() -> &'static Mutex<VecDeque<Saved>> {
    static SLOTS: OnceLock<Mutex<VecDeque<Saved>>> = OnceLock::new();
    SLOTS.get_or_init(Default::default)
}

pub(super) fn fingerprint(detail: &DbConversationDetail) -> Option<[u8; 32]> {
    let mut digest = Sha256::new();
    let mut writer = BufWriter::new(&mut digest);
    serde_json::to_writer(&mut writer, detail).ok()?;
    writer.flush().ok()?;
    drop(writer);
    Some(digest.finalize().into())
}

fn metadata(root: &Path, generation: &str) -> Option<Files> {
    let mut files = Files::new();
    for item in std::fs::read_dir(root.join(generation)).ok()? {
        let item = item.ok()?;
        let meta = item.metadata().ok()?;
        if !meta.is_file() || files.len() >= MAX_PAGES {
            return None;
        }
        files.insert(item.file_name(), (meta.len(), meta.modified().ok()?));
    }
    Some(files)
}

pub(super) fn matches(
    root: &Path,
    (id, index): (i32, &HistoryCacheIndex),
    digest: Option<&[u8; 32]>,
) -> bool {
    let Some(digest) = digest else { return false };
    let Ok(cache) = recent().lock() else {
        return false;
    };
    let Some(saved) = cache.iter().find(|s| s.id == id && &s.digest == digest) else {
        return false;
    };
    // 必须是本进程成功发布的同一代索引。缺页、分页边界变化和文件改写均需重建。
    &saved.index == index && metadata(root, &index.directory).as_ref() == Some(&saved.files)
}

pub(super) fn remember(
    root: &Path,
    (id, index): (i32, &HistoryCacheIndex),
    digest: Option<[u8; 32]>,
) {
    let Some(digest) = digest else { return };
    let Some(files) = metadata(root, &index.directory) else {
        return;
    };
    if files.len() != index.pages.len() {
        return;
    }
    if let Ok(mut cache) = recent().lock() {
        cache.retain(|s| s.id != id);
        if cache.len() >= LIMIT {
            cache.pop_front();
        }
        cache.push_back(Saved {
            id,
            index: index.clone(),
            digest,
            files,
        });
    }
}
