use super::*;

pub(super) const STATES: [(&str, &str, u32); 4] = [
    ("in_progress", "进行中", 0xfacc15),
    ("pending_review", "待复查", 0x3b82f6),
    ("completed", "已完成", 0x22c55e),
    ("cancelled", "已取消", 0xef4444),
];
pub(super) const AGENTS: [(&str, &str); 13] = [
    ("codex", "星河"),
    ("hermes", "赫尔墨斯"),
    ("open_code", "云舟"),
    ("open_claw", "开放之爪"),
    ("code_buddy", "青岚"),
    ("claude_code", "远山"),
    ("gemini", "流光"),
    ("cline", "逐风"),
    ("kimi_code", "月白"),
    ("pi", "墨川"),
    ("grok", "知微"),
    ("cursor", "Cursor"),
    ("deepseek", "DeepSeek Harness"),
];
impl Manager {
    pub(super) fn agent_name<'a>(&'a self, key: &'a str) -> &'a str {
        AGENTS
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, name)| *name)
            .or_else(|| {
                self.agents
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, name)| name.as_str())
            })
            .unwrap_or(key)
    }
}
impl Row {
    pub(super) fn title(&self) -> &str {
        self.chat
            .title
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("未命名会话")
    }
}
