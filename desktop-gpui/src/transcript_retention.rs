use super::{source::Block, History, Record};
use gpui_kit::*;
use serde_json::Value;
use std::{collections::HashMap, time::Duration};

// 与服务端每页 120 条对齐。回到底部后留最新页和半页缓冲，始终按完整回合回收。
pub(super) const PAGE: usize = 120;
const HIGH_WATER: usize = PAGE * 2;
const KEEP: usize = PAGE + PAGE / 2;
const EXTRA_BYTES: usize = 6 * 1024 * 1024;
const COOL_DOWN: Duration = Duration::from_millis(1500);
const SAVED_CHOICES: usize = PAGE;

#[derive(Default)]
pub(super) struct Retention {
    pub(super) latest_start: Option<usize>,
    cut: usize,
    pending: Option<Task<()>>,
    pub(super) choices: HashMap<String, bool>,
}

impl Record {
    fn payload_bytes(&self) -> usize {
        self.blocks.iter().map(|block| match block {
            Block::Text(text) => text.len(),
            Block::Image(image) => image.inline_bytes(),
            Block::Step(step) => step.detail.len(),
            Block::Result { step, images, .. } => step.detail.len()
                + images.iter().map(|image| image.inline_bytes()).sum::<usize>(),
            Block::Resource(link) => link.name.len() + link.uri.len(),
        }).sum()
    }
}

impl History {
    pub(super) fn plan_retention(&mut self, data: &Value, older: bool) {
        let plan = &mut self.retention;
        plan.pending.take();
        plan.cut = 0;
        // 只释放能用 before 游标原样读回的连续前缀，保留最新服务页与整个对话轮。
        if data["history_stale"] == true {
            plan.latest_start = None;
            return;
        }
        if !older {
            plan.latest_start = data["history_start"].as_u64().map(|n| n as usize);
        }
        let Some(end) = data["history_total_turns"].as_u64() else { return };
        if self.first + self.records.len() != end as usize {
            return;
        }
        let Some(start) = plan.latest_start else { return };
        let prefix = start.saturating_sub(self.first);
        if prefix == 0 || prefix >= self.records.len() {
            return;
        }
        let mut keep_from = if self.records.len() > HIGH_WATER {
            self.records.len() - KEEP
        } else {
            0
        };
        let mut bytes = 0;
        for i in (keep_from..prefix).rev() {
            bytes += self.records[i].payload_bytes();
            if bytes > EXTRA_BYTES {
                keep_from = i + 1;
                break;
            }
        }
        if keep_from > 0 {
            // 某些星河回合含上千条工具记录。保留区没有用户行时，退到上一个完整回合。
            plan.cut = (keep_from..=prefix)
                .chain((1..keep_from.min(prefix + 1)).rev())
                .find(|&i| self.records[i].role == "user")
                .unwrap_or(0);
        }
    }

    fn reclaim_boundary(&self) -> Option<(usize, usize)> {
        let cut = self.retention.cut;
        if cut == 0 || !self.layout.is_following_tail() {
            return None;
        }
        // 首行是分页入口。若预定边界仍在视口中，保留所有可见行并向前寻找用户行。
        let top = self.layout.logical_scroll_top().item_ix.saturating_sub(1);
        let key = &self.records.get(cut)?.key;
        let target = self.rows.iter().position(|(id, _)| id == key)?;
        let limit = target.min(top);
        let rows = self.rows[..=limit].iter().rposition(|(_, turn)| turn.role() == "user")?;
        let retained = &self.rows[rows].0;
        let count = self.records[..=cut].iter().rposition(|r| &r.key == retained)?;
        (rows > 0 && count > 0).then_some((rows, count))
    }

    fn reclaim(&mut self) -> bool {
        let Some((rows, count)) = self.reclaim_boundary() else { return false };
        for (key, turn) in self.rows[..rows].iter().rev() {
            if self.retention.choices.len() == SAVED_CHOICES {
                break;
            }
            if let Some(choice) = turn.disclosure_choice() {
                self.retention.choices.insert(key.clone(), choice);
            }
        }
        self.retention.cut = 0;
        self.records.drain(..count);
        self.rows.drain(..rows);
        self.records.shrink_to_fit();
        self.rows.shrink_to_fit();
        self.first += count;
        self.layout.splice(1..1 + rows, 0);
        self.layout.remeasure_items(0..1);
        self.navigation = Default::default();
        self.navigation.rebuild(self.rows.iter().map(|(_, t)| (t.role(), t.content.as_str())));
        self.navigation.update_current(0, true);
        self.tail_changed();
        true
    }
}

impl crate::workspace::Workspace {
    pub(crate) fn schedule_history_reclaim(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.history.retention;
        if self.reading_history {
            state.pending.take();
            return;
        }
        if state.cut == 0 || state.pending.is_some() || self.streaming || self.busy || self.pending {
            return;
        }
        let epoch = self.epoch;
        state.pending = Some(cx.spawn(async move |owner, cx| {
            cx.background_executor().timer(COOL_DOWN).await;
            let _ = owner.update(cx, |s, cx| {
                s.history.retention.pending.take();
                if s.epoch == epoch && s.reclaimable() && s.history.reclaim() {
                    s.before = s.history.first();
                    cx.notify();
                }
            });
        }));
    }

    fn reclaimable(&self) -> bool {
        !self.reading_history && !self.streaming && !self.busy && !self.pending
            && !self.older_pending && !self.history.fetching && self.tail.is_empty()
            && self.history.pending_row().is_none() && self.dialog_count == 0
            && self.conversation_share.is_none()
    }
}
