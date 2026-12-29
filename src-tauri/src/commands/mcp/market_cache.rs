use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::app_error::AppCommandError;

const MARKER: &str = ".iyw-artifact";
const BUFFER_BYTES: usize = 64 * 1024;

#[derive(Serialize, Deserialize, PartialEq)]
struct Inventory {
    digest: String,
    files: BTreeMap<String, String>,
}

fn plain(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
    }
    !metadata.file_type().is_symlink()
}

fn plain_directory(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|info| plain(&info) && info.is_dir())
}

pub(super) fn prepare_root(root: &Path) -> Result<(), AppCommandError> {
    let parent = root.parent().ok_or_else(invalid)?;
    std::fs::create_dir_all(parent).map_err(|_| invalid())?;
    if !plain_directory(parent) {
        return Err(invalid());
    }
    std::fs::create_dir_all(root).map_err(|_| invalid())?;
    if !plain_directory(root) {
        return Err(invalid());
    }
    Ok(())
}

pub(super) fn managed(path: &Path) -> bool {
    path.parent().is_some_and(plain_directory)
        && path
            .parent()
            .and_then(Path::parent)
            .is_some_and(plain_directory)
        && plain_directory(path)
        && std::fs::symlink_metadata(path.join(MARKER))
            .is_ok_and(|info| plain(&info) && info.is_file())
}

pub(super) fn valid(path: &Path, digest: &str) -> bool {
    if !managed(path) {
        return false;
    }
    let Ok(raw) = std::fs::read(path.join(MARKER)) else {
        return false;
    };
    let Ok(saved) = serde_json::from_slice::<Inventory>(&raw) else {
        return false;
    };
    inventory(path, digest).is_ok_and(|actual| saved == actual)
}

pub(super) fn write(path: &Path, digest: &str) -> Result<(), AppCommandError> {
    let value = inventory(path, digest)?;
    let bytes = serde_json::to_vec(&value).map_err(|_| invalid())?;
    std::fs::write(path.join(MARKER), bytes).map_err(|_| invalid())
}

fn inventory(root: &Path, digest: &str) -> Result<Inventory, AppCommandError> {
    let mut pending = vec![root.to_path_buf()];
    let mut files = BTreeMap::new();
    let mut expanded = 0_u64;
    let mut entries = 0;
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(directory).map_err(|_| invalid())? {
            let entry = entry.map_err(|_| invalid())?;
            let path = entry.path();
            if path == root.join(MARKER) {
                continue;
            }
            entries += 1;
            if entries > super::market_artifact::MAX_FILES {
                return Err(invalid());
            }
            let metadata = std::fs::symlink_metadata(&path).map_err(|_| invalid())?;
            if !plain(&metadata) {
                return Err(invalid());
            }
            if metadata.is_dir() {
                pending.push(path);
                continue;
            }
            expanded = expanded.checked_add(metadata.len()).ok_or_else(invalid)?;
            if !metadata.is_file() {
                return Err(invalid());
            }
            let relative = path
                .strip_prefix(root)
                .map_err(|_| invalid())?
                .to_string_lossy()
                .replace('\\', "/");
            files.insert(relative, hash(&path)?);
        }
    }
    Ok(Inventory {
        digest: digest.to_owned(),
        files,
    })
}

fn hash(path: &Path) -> Result<String, AppCommandError> {
    let mut file = std::fs::File::open(path).map_err(|_| invalid())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; BUFFER_BYTES];
    let mut total = 0_u64;
    loop {
        let count = file.read(&mut buffer).map_err(|_| invalid())?;
        if count == 0 {
            break;
        }
        total = total.checked_add(count as u64).ok_or_else(invalid)?;
        hasher.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn invalid() -> AppCommandError {
    AppCommandError::configuration_invalid("连接器受管文件校验失败，请检查安装目录")
}
