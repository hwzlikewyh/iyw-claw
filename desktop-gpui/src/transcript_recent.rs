use super::{History, PreparedPage, Record};
use crate::{service::Conversation, session_usage::SessionUsage, workspace::Workspace};
use gpui_kit::*;
use std::{
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

// 仅保留最近切出的末页记录。预算从响应大小扣除已释放的图片编码和工具文本。
const MAX_PAGES: usize = 4;
const MAX_BYTES: usize = 4 * 1024 * 1024;
// 活动会话的数据新鲜度和切出后的缓存期限分开，减少过期缓存又不增加前台刷新。
const SWITCH_WINDOW: Duration = Duration::from_secs(2);
const MAX_AGE: Duration = Duration::from_secs(30);
const INACTIVE_LIMIT: Duration = Duration::from_secs(8);
const LARGE_PAGE: usize = 1024 * 1024;
const LARGE_PAGE_LIMIT: Duration = Duration::from_secs(4);

#[derive(Clone, Copy)]
pub(super) struct Receipt {
    refresh: bool,
    at: Instant,
    bytes: usize,
}

impl Receipt {
    fn inactive_window(self) -> Duration {
        if self.bytes >= LARGE_PAGE { LARGE_PAGE_LIMIT } else { INACTIVE_LIMIT }
    }

    fn inactive_deadline(self) -> Instant {
        (self.at + MAX_AGE).min(Instant::now() + self.inactive_window())
    }
}

impl PreparedPage {
    pub(crate) fn reusable_start(&self, selected: Option<&Conversation>) -> Option<usize> {
        let summary = serde_json::from_value::<Conversation>(self.data["summary"].clone()).ok()?;
        if !matches_chat(selected?, &summary) || summary.status == "in_progress" {
            return None;
        }
        self.complete_start()
    }

    fn complete_start(&self) -> Option<usize> {
        if self.bytes > MAX_BYTES
            || !self.data["in_flight_user_turn_id"].is_null()
            || self.records.is_empty() || self.records.len() > super::retention::PAGE
        {
            return None;
        }
        let first = usize::try_from(self.data["history_start"].as_u64()?).ok()?;
        let total = usize::try_from(self.data["history_total_turns"].as_u64()?).ok()?;
        let keys: std::collections::HashSet<_> = self.records.iter().map(|r| &r.key).collect();
        (first.checked_add(self.records.len())? == total && keys.len() == self.records.len())
            .then_some(first)
    }
}

pub(crate) struct Page {
    expires: Instant,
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
    pending: VecDeque<(i32, u64, Instant)>,
    expiry: Option<Task<()>>,
    last_open: Option<Instant>,
    switching: bool,
}

impl Recent {
    pub(crate) fn forget(&mut self, id: i32) {
        self.pending.retain(|(chat, _, _)| *chat != id);
        self.pages.retain(|p| p.chat.id != id);
        if self.pages.is_empty() {
            self.expiry = None;
        }
    }

    fn await_refresh(&mut self, id: i32, epoch: u64) {
        self.pending.retain(|(old, _, _)| *old != id);
        if self.pending.len() >= MAX_PAGES {
            self.pending.pop_front();
        }
        self.pending.push_back((id, epoch, Instant::now()));
    }

    fn insert(&mut self, page: Page) {
        self.forget(page.chat.id);
        if self.pages.iter().all(|old| old.expires > page.expires) {
            self.expiry = None;
        }
        self.pages.push_back(page);
        while self.pages.len() > MAX_PAGES
            || self.pages.iter().map(|p| p.receipt.bytes).sum::<usize>() > MAX_BYTES
        {
            self.pages.pop_front();
        }
    }

    pub(crate) fn switching(&self) -> bool {
        self.switching && self.last_open.is_some_and(|at|at.elapsed()<SWITCH_WINDOW)
    }

    pub(crate) fn take(&mut self, chat: &Conversation) -> Option<Page> {
        let now = Instant::now();
        self.switching = self.last_open.replace(now)
            .is_some_and(|at| now.saturating_duration_since(at) < SWITCH_WINDOW);
        self.pending.retain(|(id, _, _)| *id != chat.id);
        let position = self.pages.iter().position(|p| p.chat.id == chat.id)?;
        let page = self.pages.remove(position)?;
        if self.pages.is_empty() {
            self.expiry = None;
        }
        (Instant::now() < page.expires && matches_chat(&page.chat, chat)).then_some(page)
    }
}

fn matches_chat(old: &Conversation, chat: &Conversation) -> bool {
    old.id == chat.id
        && old.folder_id == chat.folder_id
        && old.external_id == chat.external_id
        && old.updated_at == chat.updated_at
        && old.agent_type == chat.agent_type
        && old.model == chat.model
        && old.status == chat.status
}

impl History {
    pub(crate) fn received(&mut self, bytes: usize, (stale, reusable): (bool, Option<usize>)) {
        // 与侧栏版本一致、只待刷新账单的末页可暂时复用。恢复此页仍要补读。
        if stale {
            self.retention.latest_start = reusable;
        }
        self.receipt = self.retention.latest_start.map(|_| Receipt {
            refresh: stale, at: Instant::now(), bytes,
        });
    }

    pub(crate) fn recently_loaded(&self) -> bool {
        self.receipt.is_some_and(|r| r.at.elapsed() < MAX_AGE) && self.in_flight_user.is_none()
    }

    fn latest_page(&self) -> Option<(usize, Vec<Rc<Record>>)> {
        let first = self.retention.latest_start?;
        let records = self.records.get(first.checked_sub(self.first)?..)?;
        (!records.is_empty() && records.len() <= super::retention::PAGE).then(|| (first, records.to_vec()))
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
        if self.pending || self.streaming || self.busy
            || !self.visible
            || !self.tail.is_empty()
            || self.history.pending_row().is_some()
        {
            return;
        }
        let Some(chat) = self.selected.clone() else { return };
        let id = chat.id;
        let pending = self.history.fetching;
        if pending && (self.history.queued_read.is_some() || self.history.is_empty()
            || self.history.in_flight_user.is_some() || chat.status == "in_progress") {
            return;
        }
        // 补账时保留已核对过的末页。重开会话仍需补读，旧请求不得写入当前视图。
        if !pending || self.history.receipt.is_some_and(|r| r.refresh) {
            self.cache_latest(chat, cx);
        }
        if pending {
            self.tabs.recent.await_refresh(id, self.epoch);
        }
    }

    fn cache_latest(&mut self, chat: Conversation, cx: &mut Context<Self>) {
        let valid = |r: &Receipt| r.bytes <= MAX_BYTES && r.at.elapsed() < MAX_AGE;
        let Some(receipt) = self.history.receipt.filter(valid) else { return };
        let Some((first, records)) = self.history.latest_page() else {
            return;
        };
        let mut usage = std::mem::take(&mut self.session_usage);
        usage.live = Default::default();
        usage.error = None;
        usage.loading = false;
        self.tabs.recent.insert(Page {
            expires: receipt.inactive_deadline(),
            chat,
            receipt,
            first,
            records,
            in_flight: self.history.in_flight_user.clone(),
            usage,
        });
        self.expire_recent(cx);
    }

    // 切走后才返回的账单核对结果只可放入原标签的短期缓存。重开、关页、隐藏或换账号即失效。
    pub(crate) fn finish_inactive_refresh(
        &mut self,
        (id, epoch): (i32, u64),
        (page, usage): (PreparedPage, SessionUsage),
        cx: &mut Context<Self>,
    ) {
        let pending = &mut self.tabs.recent.pending;
        let Some(index) = pending.iter().position(|&(chat, old, _)| chat == id && old == epoch) else {
            return;
        };
        let Some((_, _, at)) = pending.remove(index) else { return };
        if page.data["history_stale"] != false { return; }
        let receipt = Receipt { at, bytes: page.bytes, refresh: false };
        let expires = at + receipt.inactive_window();
        if !self.visible || self.active(id) || !self.tabs.order.contains(&Some(id))
            || expires <= Instant::now()
        {
            return;
        }
        let Some(first) = page.complete_start() else { return };
        let Some((_, chat)) = self.tabs.contexts.get(&id) else { return };
        let Ok(summary) = serde_json::from_value::<Conversation>(page.data["summary"].clone()) else {
            return;
        };
        if !matches_chat(chat, &summary) || self.sessions.iter().any(|s| s.id == id && !matches_chat(s, chat)) {
            return;
        }
        self.tabs.recent.insert(Page {
            expires, receipt, first, usage,
            chat: summary,
            records: page.records.into_iter().map(Rc::new).collect(),
            in_flight: None,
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
                let now = Instant::now();
                cache.pages.retain(|p| now < p.expires);
                let next = cache.pages.iter().map(|p| p.expires).min();
                if next.is_none() {
                    cache.expiry = None
                }
                next
            });
            let Ok(Some(at)) = next else { break };
            cx.background_executor()
                .timer(at.saturating_duration_since(Instant::now()))
                .await;
        }));
    }

    pub(crate) fn open_latest(&mut self, latest: Option<Page>, cx: &mut Context<Self>) {
        let Some(page) = latest else {
            self.status = "正在打开会话…".into();
            return self.load_history(false, cx);
        };
        let refresh = page.receipt.refresh;
        let in_progress = page.chat.status == "in_progress";
        self.session_usage = self.history.restore(page, cx);
        self.before = self.history.first();
        self.refresh_reply_artifacts(cx);
        if in_progress || self.history.in_flight_user.is_some() {
            self.load_history(false, cx);
        } else if refresh {
            self.settle_history(cx);
        }
    }

    pub(crate) fn forget_recent_history(&mut self) {
        self.tabs.recent = Default::default();
        self.history.receipt = None;
    }
}
