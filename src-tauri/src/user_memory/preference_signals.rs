use super::{UserMemoryCandidate, UserMemoryCandidateSignal};
use std::collections::BTreeSet;

const MIN_INDEPENDENT_CHATS: usize = 2;
const MAX_SHORT_FEEDBACK: usize = 48;
const TOPICS: &[(&str, &[&str])] = &[
    (
        "layout",
        &[
            "渐变", "界面", "布局", "页面", "卡片", "留白", "排版", "配色", "layout", "design",
            "spacing",
        ],
    ),
    (
        "reply",
        &[
            "回答", "回复", "简短", "精简", "详细", "解释", "简洁", "concise", "reply", "answer",
        ],
    ),
    (
        "code",
        &["代码", "函数", "重构", "编程", "code", "refactor"],
    ),
    ("report", &["周报", "日报", "报告", "report"]),
];

fn category(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    TOPICS
        .iter()
        .find(|(_, words)| words.iter().any(|word| lower.contains(*word)))
        .map(|(key, _)| *key)
}

// 仅匹配窄范围的可逆风格反馈。一次性要求、转述与任意自由文本不做本地推断。
pub(super) fn feedback(input: &str) -> Option<&str> {
    let text = input.trim().trim_end_matches(['。', '！', '!', '.']);
    if text.chars().count() > MAX_SHORT_FEEDBACK {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "回复简短一点"
            | "回复简洁一点"
            | "回答简短一点"
            | "少解释一点"
            | "解释详细一点"
            | "界面紧凑一点"
            | "布局紧凑一点"
            | "页面少用卡片"
            | "不要用渐变"
            | "减少留白"
            | "keep replies concise"
            | "use a compact layout"
            | "less spacing"
            | "explain in detail"
    )
    .then_some(text)
}

pub(super) fn query_alias(query: &str) -> Option<String> {
    category(query).map(|key| format!("iyw preference {key}"))
}

pub(super) fn candidate_alias(candidate: &UserMemoryCandidate) -> Option<String> {
    if candidate.signal != UserMemoryCandidateSignal::Preference
        || feedback(&candidate.content).is_none()
    {
        return None;
    }
    let chats = candidate
        .observations
        .iter()
        .filter(|o| {
            o.source_excerpt
                .as_deref()
                .is_some_and(|s| s.trim() == candidate.content.trim())
        })
        .filter_map(|o| o.conversation_id.as_deref())
        .collect::<BTreeSet<_>>();
    if chats.len() < MIN_INDEPENDENT_CHATS {
        return None;
    }
    query_alias(&candidate.content)
}
