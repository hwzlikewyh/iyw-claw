use super::*;
use iyw_claw_lib::update::release_history::ReleaseHistoryItem;

const TTL: Duration = Duration::from_secs(30);
const BYTE_LIMIT: usize = 64 * 1024;

// 只复用已确认的同一发布记录。关窗时释放 Markdown 视图、图像和未完成的读取。
pub(super) struct CachedNotes {
    channel: &'static str,
    items: Vec<ReleaseHistoryItem>,
    _expiry: Task<()>,
}

impl UpdateCheck {
    pub(super) fn remember_notes(
        &mut self,
        channel: &'static str,
        items: &[ReleaseHistoryItem],
        cx: &mut Context<Self>,
    ) {
        if items.is_empty() {
            return;
        }
        let size = items
            .iter()
            .map(|i| {
                i.title.len()
                    + i.notes.len()
                    + i.version.len()
                    + i.channel.len()
                    + i.published_at.as_ref().map_or(0, String::len)
            })
            .sum::<usize>();
        if size > BYTE_LIMIT {
            return;
        }
        let expiry = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(TTL).await;
            let _ = view.update(cx, |s, _| s.cached_notes = None);
        });
        self.cached_notes = Some(CachedNotes {
            channel,
            items: items.to_vec(),
            _expiry: expiry,
        });
    }

    pub(super) fn recent_notes(&self, channel: &str) -> Option<Vec<ReleaseHistoryItem>> {
        let version = self.available()?;
        let recent = self.cached_notes.as_ref()?;
        let same = recent.channel == channel
            && recent
                .items
                .iter()
                .any(|item| item.version.trim().trim_start_matches(['v', 'V']) == version);
        same.then(|| recent.items.clone())
    }
}
