use super::{super::History, footer};
use crate::turn_usage::Usage;
use std::collections::{HashMap, HashSet};

impl History {
    // 只替换对应回复的金额和页脚。正文、图片、工具折叠状态和滚动位置不变。
    pub(crate) fn sync_receipts(&mut self, receipts: Option<&HashMap<String, Usage>>) {
        let mut changed = HashSet::new();
        let mut claimed = HashSet::new();
        for record in self
            .records
            .iter()
            .rev()
            .filter(|row| row.role == "assistant")
        {
            let id = record
                .fork_target
                .as_ref()
                .map_or(record.key.as_str(), |(_, id)| id.as_str());
            let receipt = match receipts {
                Some(all) => {
                    let Some(value) = all.get(id) else { continue };
                    if !claimed.insert(id) {
                        continue;
                    }
                    Some(value.clone())
                }
                None => None,
            };
            if Usage::apply_receipt(&mut record.usage.borrow_mut(), receipt) {
                changed.insert(record.key.as_str());
            }
        }
        if changed.is_empty() {
            return;
        }
        for (index, (_, turn)) in self.rows.iter_mut().enumerate() {
            if turn
                .records
                .iter()
                .any(|r| changed.contains(r.key.as_str()))
            {
                turn.stats = footer::Stats::read(&turn.records, turn.duration);
                self.layout.remeasure_items(index + 1..index + 2);
            }
        }
        self.tail_changed();
    }
}
