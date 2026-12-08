use super::*;

impl LiveReply {
    pub(crate) fn has_final_text(&self, cx: &App) -> bool {
        matches!(self.parts.last(), Some((_, Part::Text(text))) if !text.read(cx).body.source().trim().is_empty())
    }

    pub(crate) fn waiting_for_archive(&self, page: &Value, cx: &App) -> bool {
        let Some((_, Part::Text(final_text))) = self.parts.last() else {
            return false;
        };
        let displayed = final_text.read(cx).body.source().trim();
        if displayed.is_empty() {
            return false;
        }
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
