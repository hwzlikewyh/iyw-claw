use super::*;

impl LiveReply {
    pub(super) fn reset_artwork(&mut self) {
        self.artwork = Default::default();
        self.seen_artwork = Default::default();
        self.fresh_artwork = None;
        self.was_live = false;
        self.artwork_key = None;
    }

    pub(super) fn sync_artwork(&mut self, snapshot: &Value, live: bool) {
        let can_open = live || self.was_live;
        self.was_live = live;
        let calls = &snapshot["active_tool_calls"];
        let Some(key) = crate::reply_artifacts::Batch::fingerprint(calls) else { return };
        if self.artwork_key == Some(key) { return; }
        self.artwork_key = Some(key);
        let results = crate::reply_artifacts::Batch::live(calls);
        if can_open {
            if let Some(index) = results.0.iter().rposition(|item| !self.seen_artwork.contains_source(item)) {
                self.fresh_artwork = Some(index);
            }
        }
        if !results.0.is_empty() {
            self.seen_artwork.extend(&results);
            self.artwork = results;
        }
    }

    fn final_text<'a>(&'a self, cx: &'a App) -> Option<&'a str> {
        for (_, part) in self.parts.iter().rev() {
            match part {
                Part::Process(p) if p.read(cx).reasoning_only() => continue,
                Part::Text(text) => return Some(text.read(cx).body.source().trim()).filter(|s| !s.is_empty()),
                _ => return None,
            }
        }
        None
    }

    pub(crate) fn has_final_text(&self, cx: &App) -> bool {
        self.final_text(cx).is_some()
    }

    pub(crate) fn waiting_for_archive(&self, page: &Value, cx: &App) -> bool {
        let Some(displayed) = self.final_text(cx) else { return false };
        let Some(turns) = page["turns"].as_array() else {
            return true;
        };
        let end = turns.iter().rposition(|turn| turn["role"] != "system");
        let Some(end) = end.filter(|&i| turns[i]["role"] == "assistant") else {
            return true;
        };
        let start = turns[..end]
            .iter()
            .rposition(|turn| turn["role"] == "user")
            .map_or(0, |i| i + 1);
        let reply = &turns[start..=end];
        if self.earlier_turn(reply) {
            return true;
        }
        // 本地归档 ID 和实时 ID 可以不同，一轮也可能分成多个文本块。
        let blocks = reply
            .iter()
            .filter(|turn| turn["role"] == "assistant")
            .filter_map(|turn| turn["blocks"].as_array())
            .flatten()
            .filter(|block| block["type"] == "text")
            .filter_map(|block| block["text"].as_str());
        let mut tail = String::new();
        for block in blocks {
            if block.trim_end().ends_with(displayed) {
                return false;
            }
            tail.push_str(block);
        }
        !tail.trim_end().ends_with(displayed)
    }

    fn earlier_turn(&self, group: &[Value]) -> bool {
        let Some(started) = self.started_at else {
            return false;
        };
        if self
            .message
            .as_deref()
            .is_some_and(|id| group.iter().any(|turn| turn["id"] == id))
        {
            return false;
        }
        let latest = group
            .iter()
            .filter(|turn| turn["role"] == "assistant")
            .flat_map(|turn| [&turn["timestamp"], &turn["completed_at"]])
            .filter_map(crate::turn_completion::millis)
            .max();
        // 部分智能体按秒保存历史时间，比较时使用同一精度。
        latest.is_some_and(|time| time.div_euclid(1000) < started.div_euclid(1000))
    }
}
