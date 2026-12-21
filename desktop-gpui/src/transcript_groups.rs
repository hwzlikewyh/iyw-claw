use super::*;
use std::ops::Range;

pub(super) fn group_ranges(records: &[Rc<Record>]) -> Vec<Range<usize>> {
    let mut groups: Vec<Range<usize>> = Vec::new();
    for (index, record) in records.iter().enumerate() {
        if let Some(previous) = groups.last_mut() {
            if previous.end == index
                && records[previous.start].role == "assistant"
                && (record.role == "assistant"
                    || (record.role == "system" && record.blocks.is_empty()))
            {
                previous.end = index + 1;
                continue;
            }
        }
        if record.role == "assistant" || !record.blocks.is_empty() {
            groups.push(index..index + 1);
        }
    }
    groups
}

impl History {
    pub(super) fn regroup(&mut self, cx: &mut App) -> Vec<usize> {
        let mut old: HashMap<_, _> = self.rows.drain(..).collect();
        let mut dirty = Vec::new();
        let boundary = self
            .in_flight_user
            .as_ref()
            .filter(|_| self.showing_live)
            .and_then(|id| {
                self.records
                    .iter()
                    .position(|r| r.role == "user" && r.key == *id)
            });
        let last = self
            .records
            .iter()
            .rposition(|record| record.role != "system");
        for range in group_ranges(&self.records) {
            let unfinished = self.cancelled
                && !self.showing_live
                && last.is_some_and(|i| range.contains(&i) && self.records[i].role == "assistant");
            if boundary.is_some_and(|index| range.start > index)
                && self.records[range.start].role == "assistant"
            {
                continue;
            }
            let saved_choice = self.retention.choices.remove(&self.records[range.start].key);
            let members = &self.records[range];
            // 向前分页会改变首条 ID。用组内旧 ID 取回已展开的过程和正文。
            let mut turn = members
                .iter()
                .find_map(|r| old.remove(&r.key))
                .unwrap_or_default();
            let content_changed = !turn.same_records(members);
            if content_changed {
                turn.update(members, cx);
            }
            if let Some(choice) = saved_choice {
                turn.restore_disclosure(choice);
            }
            let completion = self
                .completions
                .iter()
                .rev()
                .find(|completion| members.iter().any(|r| r.matches_completion(completion)));
            let outcome = match completion {
                Some(record) => record.outcome,
                None if unfinished => crate::turn_completion::Outcome::Interrupted,
                None => Default::default(),
            };
            let timing = completion.and_then(|record| record.first_response_ms);
            let timing_changed = timing != turn.first_response_ms;
            turn.first_response_ms = timing;
            if turn.set_outcome(outcome) || content_changed || timing_changed {
                dirty.push(self.rows.len());
            }
            self.rows.push((members[0].key.clone(), turn));
        }
        self.navigation.rebuild(
            self.rows
                .iter()
                .map(|(_, row)| (row.role(), row.content.as_str())),
        );
        dirty
    }
}
