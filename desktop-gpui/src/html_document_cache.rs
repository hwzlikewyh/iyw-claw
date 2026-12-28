use super::*;
use gpui_kit::{App, Global, Task};
use std::time::{Duration, SystemTime};

const MAX_CACHED_BYTES: usize = 8 * 1024 * 1024;
const KEEP_AFTER_CLOSE: Duration = Duration::from_millis(1500);

#[derive(PartialEq)]
pub(super) struct Identity {
    path: PathBuf,
    length: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
}

impl Identity {
    pub(super) fn new(path: &Path, info: &std::fs::Metadata) -> Option<Self> {
        Some(Self {
            path: path.to_owned(),
            length: info.len(),
            modified: info.modified().ok()?,
            created: info.created().ok(),
        })
    }
}

// 短暂复用最近一份源文件。解码图片与网页控件有各自的释放时机。
struct Recent {
    source: Option<Arc<Source>>,
    _expiry: Task<()>,
}
impl Global for Recent {}

impl Source {
    pub(in crate::html_document) fn recent(cx: &App) -> Option<Arc<Source>> {
        cx.try_global::<Recent>()?.source.clone()
    }

    pub(in crate::html_document) fn forget_recent(cx: &mut App) {
        if cx.has_global::<Recent>() {
            cx.global_mut::<Recent>().source.take();
        }
    }

    pub(in crate::html_document) fn retain_briefly(self: Arc<Self>, cx: &mut App) {
        let bytes = self.files.values().map(Vec::len).sum::<usize>();
        if self.identity.is_none() || bytes == 0 || bytes > MAX_CACHED_BYTES {
            return;
        }
        let cached = Arc::downgrade(&self);
        let expiry = cx.spawn(async move |cx| {
            cx.background_executor().timer(KEEP_AFTER_CLOSE).await;
            cx.update(|cx| {
                let slot = &mut cx.global_mut::<Recent>().source;
                if slot
                    .as_ref()
                    .is_some_and(|s| cached.as_ptr() == Arc::as_ptr(s))
                {
                    slot.take();
                }
            });
        });
        cx.set_global(Recent {
            source: Some(self),
            _expiry: expiry,
        });
    }

    pub(super) fn unchanged(&self, identity: &Option<Identity>, root: Option<&Path>) -> bool {
        identity.is_some() && self.identity == *identity && self.root.as_deref() == root
    }
}
