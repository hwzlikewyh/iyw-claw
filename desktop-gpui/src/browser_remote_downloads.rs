use super::*;

#[derive(serde::Deserialize)]
pub(crate) struct Remote {
    id: String,
    filename: String,
    status: String,
    received: u64,
    total: Option<u64>,
    path: Option<PathBuf>,
}

impl Remote {
    fn apply(&self, item: &mut Item) {
        item.received_bytes = self.received;
        item.total_bytes = self.total;
        item.status = match self.status.as_str() {
            "in_progress" => Status::InProgress,
            "cancelled" => Status::Cancelled,
            "completed" => Status::Completed,
            _ => Status::Failed,
        };
        if let Some(path) = &self.path {
            item.path.clone_from(path);
        }
    }
}

impl Downloads {
    pub(crate) fn remote_id(&self, id: u64) -> Option<String> {
        self.0.borrow().get(&id)?.remote.clone()
    }

    pub(crate) fn merge_remote(&self, list: &[Remote]) {
        let mut records = self.0.borrow_mut();
        for remote in list {
            let id = records
                .values()
                .find(|item| item.remote.as_deref() == Some(&remote.id))
                .map(|item| item.id)
                .unwrap_or_else(|| {
                    let mut id = u64::MAX;
                    while records.contains_key(&id) {
                        id -= 1;
                    }
                    id
                });
            let item = records.entry(id).or_insert_with(|| Item {
                id,
                filename: safe_filename(&remote.filename),
                status: Status::InProgress,
                received_bytes: 0,
                total_bytes: None,
                root: download_root(),
                path: PathBuf::new(),
                handle: None,
                remote: Some(remote.id.clone()),
                started: Instant::now(),
            });
            remote.apply(item);
        }
        prune(&mut records);
    }
}

pub(super) fn verified_download(item: &Item) -> Option<PathBuf> {
    if item.status != Status::Completed {
        return None;
    }
    let root = dirs::download_dir()?
        .join(crate::desktop_brand::name())
        .canonicalize()
        .ok()?;
    let path = item.path.canonicalize().ok()?;
    (path.is_file() && path.starts_with(root)).then_some(path)
}

pub(super) fn refresh_items(records: &Rc<RefCell<HashMap<u64, Item>>>) -> (Vec<Item>, bool, bool) {
    let mut records = records.borrow_mut();
    let mut changed = false;
    let mut active = false;
    for item in records.values_mut() {
        if item.status != Status::InProgress {
            continue;
        }
        if item.remote.is_some() {
            continue;
        }
        active = true;
        if let Some(handle) = &item.handle {
            let progress = handle.progress();
            changed |= progress.received_bytes != item.received_bytes
                || progress.total_bytes != item.total_bytes;
            item.received_bytes = progress.received_bytes;
            item.total_bytes = progress.total_bytes;
        }
    }
    prune(&mut records);
    (sorted_items(&records), changed, active)
}
