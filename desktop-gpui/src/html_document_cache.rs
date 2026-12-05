use super::*;
use std::sync::{Mutex, OnceLock};

const MAX_CACHED_BYTES: usize = 8 * 1024 * 1024;

#[derive(PartialEq)]
struct Identity {
    path: PathBuf,
    length: u64,
    modified: std::time::SystemTime,
}
struct Cached {
    identity: Identity,
    source: Arc<Source>,
}
static CACHE: OnceLock<Mutex<Option<Cached>>> = OnceLock::new();

pub(super) fn load(path: &Path, cancel: Arc<AtomicBool>) -> Result<Arc<Source>, String> {
    let metadata = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let identity = Identity {
        path: path.to_owned(),
        length: metadata.len(),
        modified: metadata.modified().map_err(|e| e.to_string())?,
    };
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    if let Some(source) = cache.lock().ok().and_then(|slot| {
        slot.as_ref()
            .filter(|entry| entry.identity == identity)
            .map(|entry| entry.source.clone())
    }) {
        return Ok(source);
    }
    let source = Arc::new(Source::bundle(path, cancel)?);
    let bytes: usize = source.files.values().map(Vec::len).sum();
    if bytes <= MAX_CACHED_BYTES {
        if let Ok(mut slot) = cache.lock() {
            *slot = Some(Cached {
                identity,
                source: source.clone(),
            });
        }
    }
    Ok(source)
}
