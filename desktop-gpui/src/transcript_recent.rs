use super::{History, Record};
use crate::{service::Conversation, session_usage::SessionUsage, workspace::Workspace};
use gpui_kit::*;
use std::{
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

// 仅保留最近切出的末页记录。预算按含账单的原始响应计，不持有列表、已解码图片或渲染实体。
const MAX_PAGES: usize = 4;
const MAX_BYTES: usize = 4 * 1024 * 1024;
const MAX_AGE: Duration = Duration::from_secs(30);

#[derive(Clone, Copy)]
pub(super) struct Receipt {
    at: Instant,
    bytes: usize,
}

struct Page {
    chat: Conversation,
    receipt: Receipt,
    first: usize,
    records: Vec<Rc<Record>>,
    in_flight: Option<String>,
    usage: SessionUsage,
}

#[derive(Default)]
pub(crate) struct Recent {
    pages: VecDeque<Page>,
    expiry: Option<Task<()>>,
}

impl Recent {
    pub(crate) fn forget(&mut self, id: i32) {
        self.pages.retain(|p| p.chat.id != id);
        if self.pages.is_empty() {
            self.expiry = None;
        }
    }

    fn insert(&mut self, page: Page) {
        self.forget(page.chat.id);
        self.pages.push_back(page);
        while self.pages.len() > MAX_PAGES
            || self.pages.iter().map(|p| p.receipt.bytes).sum::<usize>() > MAX_BYTES
        {
            self.pages.pop_front();
        }
    }

    fn take(&mut self, chat: &Conversation) -> Option<Page> {
        let position = self.pages.iter().position(|p| p.chat.id == chat.id)?;
        let page = self.pages.remove(position)?;
        let old = &page.chat;
        (page.receipt.at.elapsed() < MAX_AGE
            && old.external_id == chat.external_id
            && old.updated_at == chat.updated_at
            && old.agent_type == chat.agent_type
            && old.model == chat.model
            && old.status == chat.status)
            .then_some(page)
    }
}

impl History {
    pub(crate) fn received(&mut self, bytes: usize, stale: bool) {
        self.receipt =
            (!stale && self.retention.latest_start.is_some() && bytes <= MAX_BYTES).then(|| Receipt {
                at: Instant::now(),
                bytes,
            });
    }

    pub(crate) fn recently_loaded(&self) -> bool {
        self.receipt.is_some_and(|r| r.at.elapsed() < MAX_AGE) && self.in_flight_user.is_none()
    }

    fn latest_page(&self) -> Option<(usize, Vec<Rc<Record>>)> {
        let first = self.retention.latest_start?;
        let records = self.records.get(first.checked_sub(self.first)?..)?;
        (!records.is_empty() && records.len() <= super::retention::PAGE)
            .then(|| (first, records.to_vec()))
    }

    fn restore(&mut self, page: Page, cx: &mut App) -> SessionUsage {
        self.first = page.first;
        self.retention.latest_start = Some(page.first);
        self.records = page.records;
        self.receipt = Some(page.receipt);
        self.in_flight_user = page.in_flight;
        self.cancelled = page.chat.status == "cancelled";
        self.regroup(cx);
        self.layout.splice(1..1, self.rows.len());
        page.usage
    }
}

impl Workspace {
    pub(crate) fn remember_latest(&mut self, cx: &mut Context<Self>) {
        if self.pending
            || self.streaming
            || self.busy
            || self.history.fetching
            || !self.tail.is_empty()
            || self.history.pending_row().is_some()
        {
            return;
        }
        let Some(chat) = self.selected.as_ref() else {
            return;
        };
        let Some(receipt) = self.history.receipt.filter(|r| r.at.elapsed() < MAX_AGE) else {
            return;
        };
        let Some((first, records)) = self.history.latest_page() else {
            return;
        };
        let mut usage = std::mem::take(&mut self.session_usage);
        usage.live = Default::default();
        usage.error = None;
        usage.loading = false;
        self.tabs.recent.insert(Page {
            chat: chat.clone(),
            receipt,
            first,
            records,
            in_flight: self.history.in_flight_user.clone(),
            usage,
        });
        self.expire_recent(cx);
    }

    fn expire_recent(&mut self, cx: &mut Context<Self>) {
        let cache = &mut self.tabs.recent;
        if cache.expiry.is_some() {
            return;
        }
        cache.expiry = Some(cx.spawn(async move |owner, cx| loop {
            let next = owner.update(cx, |s, _| {
                let cache = &mut s.tabs.recent;
                cache.pages.retain(|p| p.receipt.at.elapsed() < MAX_AGE);
                let next = cache.pages.iter().map(|p| p.receipt.at).min();
                if next.is_none() {
                    cache.expiry = None
                }
                next
            });
            let Ok(Some(at)) = next else { break };
            cx.background_executor()
                .timer(MAX_AGE.saturating_sub(at.elapsed()))
                .await;
        }));
    }

    pub(crate) fn open_latest(&mut self, chat: &Conversation, cx: &mut Context<Self>) {
        let Some(page) = self.tabs.recent.take(chat) else {
            self.status = "正在打开会话…".into();
            return self.load_history(false, cx);
        };
        self.session_usage = self.history.restore(page, cx);
        self.before = self.history.first();
        self.refresh_reply_artifacts(cx);
        if chat.status == "in_progress" || self.history.in_flight_user.is_some() {
            self.load_history(false, cx);
        }
    }

    pub(crate) fn forget_recent_history(&mut self) {
        self.tabs.recent = Default::default();
        self.history.receipt = None;
    }
}
