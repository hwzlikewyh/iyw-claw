use gpui_kit::*;
use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    time::Instant,
};

const MAX_HISTORY: usize = 100;
const MAX_UNIQUE_PATH_ATTEMPTS: usize = 16;

#[path = "browser_downloads_view.rs"]
mod view;
#[path = "browser_remote_downloads.rs"]
mod remote;
pub(crate) use remote::Remote;
pub(crate) use view::panel;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    InProgress,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Clone)]
pub(crate) struct Item {
    pub id: u64,
    pub filename: String,
    pub status: Status,
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
    root: PathBuf,
    path: PathBuf,
    handle: Option<wry::DownloadHandle>,
    remote: Option<String>,
    started: Instant,
}

#[derive(Clone, Default)]
pub(crate) struct Downloads(Rc<RefCell<HashMap<u64, Item>>>);

#[derive(Clone)]
pub(crate) struct WeakDownloads(Weak<RefCell<HashMap<u64, Item>>>);

impl Global for Downloads {}

impl Downloads {
    pub(crate) fn global(cx: &mut App) -> Self {
        if let Some(downloads) = cx.try_global::<Self>() {
            return downloads.clone();
        }
        let downloads = Self::default();
        cx.set_global(downloads.clone());
        downloads
    }

    pub(crate) fn downgrade(&self) -> WeakDownloads {
        WeakDownloads(Rc::downgrade(&self.0))
    }

    pub(crate) fn items(&self) -> Vec<Item> {
        sorted_items(&self.0.borrow())
    }

    pub(crate) fn refresh(&self) -> (Vec<Item>, bool, bool) {
        remote::refresh_items(&self.0)
    }

    pub(crate) fn cancel(&self, id: u64) {
        cancel_item(&self.0, id);
    }

    pub(crate) fn completed_path(&self, id: u64) -> Option<PathBuf> {
        let records = self.0.borrow();
        let item = records.get(&id)?;
        if item.remote.is_some() {
            return remote::verified_download(item);
        }
        (item.status == Status::Completed
            && item.path.starts_with(&item.root)
            && item.path.is_file())
        .then(|| item.path.clone())
    }
}

impl Drop for Downloads {
    fn drop(&mut self) {
        if Rc::strong_count(&self.0) != 1 {
            return;
        }
        let (handles, paths) = {
            let mut records = self.0.borrow_mut();
            take_active_downloads(&mut records)
        };
        for handle in handles {
            handle.cancel();
        }
        for path in paths {
            remove_partial_download(&path);
        }
    }
}

impl WeakDownloads {
    pub(crate) fn begin(&self, destination: &mut PathBuf, handle: wry::DownloadHandle) -> bool {
        let Some(records) = self.0.upgrade() else {
            return false;
        };
        let Some(filename) = destination.file_name().and_then(|name| name.to_str()) else {
            return false;
        };
        let root = download_root();
        if let Err(error) = fs::create_dir_all(&root) {
            eprintln!("无法创建浏览器下载目录：{error}");
            return false;
        }
        let filename = safe_filename(filename);
        let mut records = records.borrow_mut();
        let path = unique_path(&root, &filename, handle.id(), &records);
        *destination = path.clone();
        records.insert(
            handle.id(),
            Item {
                id: handle.id(),
                filename,
                status: Status::InProgress,
                received_bytes: 0,
                total_bytes: None,
                root: root.clone(),
                path,
                remote: None,
                handle: Some(handle),
                started: Instant::now(),
            },
        );
        true
    }

    pub(crate) fn finish(&self, id: u64, path: Option<PathBuf>, success: bool) {
        let Some(records) = self.0.upgrade() else {
            return;
        };
        let mut records = records.borrow_mut();
        finish_item(&mut records, id, path, success);
    }
}

fn sorted_items(records: &HashMap<u64, Item>) -> Vec<Item> {
    let mut items = records.values().cloned().collect::<Vec<_>>();
    items.sort_by_key(|item| std::cmp::Reverse(item.started));
    items
}

fn cancel_item(records: &Rc<RefCell<HashMap<u64, Item>>>, id: u64) {
    let handle = {
        let mut records = records.borrow_mut();
        let Some(item) = records.get_mut(&id) else {
            return;
        };
        if item.status != Status::InProgress {
            return;
        }
        item.status = Status::Cancelled;
        item.handle.take()
    };
    if let Some(handle) = handle {
        handle.cancel();
    }
}

fn take_active_downloads(
    records: &mut HashMap<u64, Item>,
) -> (Vec<wry::DownloadHandle>, Vec<PathBuf>) {
    let mut handles = Vec::new();
    let mut paths = Vec::new();
    for item in records.values_mut() {
        if item.status != Status::InProgress {
            continue;
        }
        item.status = Status::Cancelled;
        paths.push(item.path.clone());
        if let Some(handle) = item.handle.take() {
            handles.push(handle);
        }
    }
    (handles, paths)
}

fn remove_partial_download(path: &Path) {
    if let Err(error) = fs::remove_file(path) {
        if error.kind() != std::io::ErrorKind::NotFound {
            eprintln!("无法清理未完成的浏览器下载：{error}");
        }
    }
}

fn finish_item(records: &mut HashMap<u64, Item>, id: u64, path: Option<PathBuf>, success: bool) {
    let Some(item) = records.get_mut(&id) else {
        return;
    };
    let cancelled = item.status == Status::Cancelled;
    item.status = if cancelled {
        Status::Cancelled
    } else if success {
        Status::Completed
    } else {
        Status::Failed
    };
    item.handle = None;
    if cancelled || !success {
        remove_partial_download(&item.path);
        return;
    }
    if let Some(path) = path.filter(|path| path.starts_with(&item.root)) {
        item.path = path;
    }
    if item.status == Status::Completed {
        item.received_bytes = fs::metadata(&item.path)
            .map(|metadata| metadata.len())
            .unwrap_or(item.received_bytes);
        item.total_bytes = Some(item.received_bytes);
    }
    prune(records);
}

fn prune(records: &mut HashMap<u64, Item>) {
    if records.len() <= MAX_HISTORY {
        return;
    }
    let mut finished = records
        .values()
        .filter(|item| item.status != Status::InProgress)
        .map(|item| (item.started, item.id))
        .collect::<Vec<_>>();
    finished.sort_unstable();
    for (_, id) in finished.into_iter().take(records.len() - MAX_HISTORY) {
        records.remove(&id);
    }
}

#[path = "browser_download_paths.rs"]
mod paths;
use paths::{download_root, safe_filename, unique_path};
