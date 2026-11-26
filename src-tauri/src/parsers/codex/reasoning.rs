use serde_json::Value;

/// 优先采用已公开的摘要；部分模型只把已流式展示的思考写入 content。
/// 不读取 encrypted_content，也不同时拼接摘要和原文，避免重复展示。
pub(super) fn text(payload: &Value) -> String {
    let summary = parts(&payload["summary"], None);
    if summary.is_empty() {
        parts(&payload["content"], Some("reasoning_text"))
    } else {
        summary
    }
}

fn parts(value: &Value, kind: Option<&str>) -> String {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter(|part| kind.is_none_or(|kind| part["type"] == kind))
        .filter_map(|part| part["text"].as_str())
        .filter(|text| !text.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}
