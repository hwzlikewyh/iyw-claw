use super::*;
use crate::transcript::PreparedPage;
use serde_json::Value;
use std::time::Duration;

const ARCHIVE_RETRY_MS: [u64; 5] = [120, 300, 700, 1500, 3000];
// 快速切过的空闲标签先显示末页。停留后再解析完整历史并按当前身份核对账单。
const SETTLE_BEFORE_REFRESH: Duration = Duration::from_millis(220);
// 首次切换尚未形成连续操作。多标签下给已验证的末页留出一次切走的时间。
const SETTLE_FIRST_TAB_SWITCH: Duration = Duration::from_millis(400);
// 仅延后已验证末页的消费核对。用户停留、归档过期或出现实时内容时仍按原路径回读。
const SETTLE_AFTER_SWITCH: Duration = Duration::from_secs(1);

impl Workspace {
    pub fn load_history(&mut self, older: bool, cx: &mut Context<Self>) {
        self.read_history((older, 0), cx);
    }

    pub(crate) fn refresh_archived_reply(&mut self, cx: &mut Context<Self>) {
        // 完成事件可能先于持久化。直接读取最新正文，避免再次命中仍标为执行中的缓存。
        self.read_history((false, 1), cx);
    }

    fn read_history(&mut self, (older, attempt): (bool, usize), cx: &mut Context<Self>) {
        if self.selected.is_none() || self.api.is_none() {
            return;
        }
        if older {
            if self.older_pending || self.before == 0 {
                return;
            }
            self.older_pending = true;
            cx.notify();
            return self.fetch_history((true, attempt), cx);
        }
        // 同一轮状态、完成事件和发送回执可能同时要求刷新。保留强制回读与重试级别。
        self.history.queued_read = Some(self.history.queued_read.unwrap_or(0).max(attempt));
        if self.history.fetching {
            return;
        }
        self.history.fetching = true;
        self.latest_request += 1;
        let ticket = (self.epoch, self.latest_request);
        let owner = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = owner.update(cx, |s, cx| {
                if (s.epoch, s.latest_request) == ticket {
                    if let Some(attempt) = s.history.queued_read.take() {
                        s.fetch_history((false, attempt), cx);
                    }
                }
            });
        });
    }

    fn fetch_history(&mut self, (older, attempt): (bool, usize), cx: &mut Context<Self>) {
        let Some(id) = self.selected.as_ref().map(|s| s.id) else { return };
        let epoch = self.epoch;
        let request = self.latest_request;
        let account = self.controls.epoch;
        let before = older.then_some(self.before);
        let settled = !self.pending && !self.busy && !self.streaming;
        self.run(
            cx,
            move |api| {
                let (mut data, bytes) = api.history_sized(id, (before, attempt > 0))?;
                let mut usage = (!older).then(|| crate::session_usage::SessionUsage::read(&mut data));
                Ok((PreparedPage::read(data, bytes, usage.as_mut()), usage))
            },
            move |this, result, cx| {
                if this.epoch != epoch || !this.active(id) {
                    if !older && attempt > 0 && settled && account == this.controls.epoch {
                        if let Ok((page, Some(usage))) = result {
                            this.finish_inactive_refresh((id, epoch), (page, usage), cx);
                        }
                    }
                    return;
                }
                if !older && this.latest_request != request {
                    return;
                }
                if older {
                    this.older_pending = false;
                } else {
                    this.history.fetching = false;
                    if let Some(next) = this.history.queued_read.take() {
                        // 进行中的读取最多追加一次。旧结果不能清空新一轮的待归档消息。
                        this.read_history((false, next.max(attempt)), cx);
                        return;
                    }
                }
                match result {
                    Ok((page, usage)) => {
                        if account != this.controls.epoch {
                            return this.load_history(older, cx);
                        }
                        if older && this.before != before.unwrap_or_default() {
                            return;
                        }
                        this.apply_history((page, usage), (older, attempt, settled), cx);
                    }
                    Err(message) => this.status = message,
                }
            },
        );
    }

    fn apply_history(
        &mut self,
        (mut page, usage): (PreparedPage, Option<crate::session_usage::SessionUsage>),
        (older, attempt, settled): (bool, usize, bool),
        cx: &mut Context<Self>,
    ) {
        let idle = settled && !self.pending && !self.busy && !self.streaming;
        let data = &page.data;
        let stale = data["history_stale"] == true;
        let empty_page = data["turns"].as_array().is_some_and(Vec::is_empty);
        if !older && stale && attempt == 0 && (empty_page || !self.history.is_empty() || !self.tail.is_empty()) {
            self.read_history((false, 1), cx);
            return;
        }
        // 请求已返回时，首轮正文仍可能尚未写入归档。保留乐观消息和实时步骤。
        let has_live_row = self.history.pending_row().is_some() || !self.tail.is_empty();
        if !older && idle && ((empty_page && has_live_row) || self.tail.waiting_for_archive(data, cx)) {
            self.retry_archive(attempt, cx);
            return;
        }
        let reusable = (stale && !older && attempt == 0 && idle && !has_live_row)
            .then(|| page.reusable_start(self.selected.as_ref())).flatten();
        self.history.update(&mut page, older, cx);
        let data = &page.data;
        if let Some(usage) = usage {
            self.history.received(page.bytes, (stale, reusable));
            self.refresh_reply_artifacts(cx);
            self.session_usage.accept(usage);
        }
        if older || self.history.first() < data["history_start"].as_u64().unwrap_or(0) as usize {
            self.session_usage.attach_earlier(data, &mut self.history);
        }
        if !older && idle {
            self.settle_archived_tail(data, cx);
        }
        if !older && stale && attempt == 0 {
            if idle && !has_live_row && data["in_flight_user_turn_id"].is_null() {
                self.settle_history(cx);
            } else {
                self.refresh_archived_reply(cx);
            }
        }
        self.before = self.history.first();
        if idle {
            self.schedule_history_reclaim(cx);
        }
        // 切入正在生成的历史时，仅有归档标记不代表本地有消息等落盘。
        if !older && idle && !stale && has_live_row && !data["in_flight_user_turn_id"].is_null() {
            self.retry_archive(attempt, cx);
        }
        if self.status == "正在打开会话…" {
            self.status.clear();
        }
    }

    pub(crate) fn settle_history(&self, cx: &mut Context<Self>) {
        let delay = if !self.history.recently_loaded() {
            SETTLE_BEFORE_REFRESH
        } else if self.tabs.recent.switching() {
            SETTLE_AFTER_SWITCH
        } else if self.tabs.contexts.len() > 1 {
            SETTLE_FIRST_TAB_SWITCH
        } else {
            SETTLE_BEFORE_REFRESH
        };
        self.refresh_after(delay, 1, cx);
    }

    fn settle_archived_tail(&mut self, data: &Value, cx: &mut Context<Self>) {
        if !data["in_flight_user_turn_id"].is_null()
            || (data["history_stale"] == true && !self.tail.has_final_text(cx))
        {
            return;
        }
        if !self.tail.is_empty() {
            self.history.stream_ended();
        }
        self.history.clear_pending();
        self.tail.acknowledge_archive();
        self.history.set_live_visible(false, cx);
        self.history.tail_changed();
    }

    fn retry_archive(&self, attempt: usize, cx: &mut Context<Self>) {
        let Some(delay) = ARCHIVE_RETRY_MS.get(attempt).copied() else {
            return;
        };
        self.refresh_after(Duration::from_millis(delay), attempt + 1, cx);
    }

    fn refresh_after(&self, delay: Duration, attempt: usize, cx: &mut Context<Self>) {
        let (epoch, request) = (self.epoch, self.latest_request);
        cx.spawn(async move |owner, cx| {
            cx.background_executor().timer(delay).await;
            let _ = owner.update(cx, |s, cx| {
                if s.epoch == epoch
                    && s.latest_request == request
                    && !s.pending
                    && !s.busy
                    && !s.streaming
                {
                    s.read_history((false, attempt), cx);
                }
            });
        })
        .detach();
    }
}
