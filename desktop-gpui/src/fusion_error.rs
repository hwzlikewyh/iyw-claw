use serde_json::Value;
const MAX_DEPTH: usize = 6;
const MAX_TEXT_BYTES: usize = 16_384;
const ERROR_KEYS: [&str; 9] = [
    "error",
    "error_details",
    "data",
    "error_info",
    "responseBody",
    "body",
    "details",
    "message",
    "code",
];
const SESSION_BINDING_UNAVAILABLE: &str = "strict_session_binding_unavailable";
const CODES: [&str; 8] = [
    SESSION_BINDING_UNAVAILABLE,
    "insufficient_points",
    "points_quota_exceeded",
    "points_balance_unavailable",
    "image_access_denied",
    "image_authorization_unavailable",
    "file_type_unsupported",
    "file_local_fallback_failed",
];

fn known(value: &str) -> Option<&'static str> {
    CODES.into_iter().find(|code| *code == value)
}
pub(crate) fn code(value: &Value) -> Option<&'static str> {
    read(value, 0)
}
pub(crate) fn text(value: &str) -> Option<&'static str> {
    parse_text(value, 0)
}
fn read(value: &Value, depth: usize) -> Option<&'static str> {
    if depth >= MAX_DEPTH {
        return None;
    }
    if let Some(text) = value.as_str() {
        return parse_text(text, depth);
    }
    let object = value.as_object()?;
    for key in ["code", "error_code"] {
        if let Some(code) = object.get(key).and_then(Value::as_str).and_then(known) {
            return Some(code);
        }
    }
    ERROR_KEYS
        .iter()
        .filter_map(|key| object.get(*key))
        .find_map(|value| read(value, depth + 1))
}
fn parse_text(text: &str, depth: usize) -> Option<&'static str> {
    if depth >= MAX_DEPTH || text.len() > MAX_TEXT_BYTES {
        return None;
    }
    let text = text.trim();
    if text
        .strip_prefix(SESSION_BINDING_UNAVAILABLE)
        .is_some_and(|tail| tail.starts_with(" (request id: ") && tail.ends_with(')'))
    {
        return Some(SESSION_BINDING_UNAVAILABLE);
    }
    if let Some(code) = known(text) {
        return Some(code);
    }
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        return read(&value, depth + 1);
    }
    // 原生传输层用独立首行保留已识别的业务码。
    if let Some((line, _)) = text.split_once('\n') {
        if let Some(code) = known(line) {
            return Some(code);
        }
    }
    let lower = text.to_ascii_lowercase();
    if ![
        "internal error",
        "acp protocol error",
        "api error",
        "apistatus error",
        "error",
        "http",
        "unexpected status",
        "request",
        "connection failed",
        "iyw image request failed",
        "mcp error",
        "tool call error",
        "event:",
        "data:",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
    {
        return None;
    }
    if let Some((start, end)) = text.find('{').zip(text.rfind('}')).filter(|(a, b)| a < b) {
        if let Ok(value) = serde_json::from_str::<Value>(&text[start..=end]) {
            if let Some(code) = read(&value, depth + 1) {
                return Some(code);
            }
        }
    }
    lower
        .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .find_map(known)
}
pub(crate) fn title(code: &str) -> &'static str {
    match code {
        SESSION_BINDING_UNAVAILABLE => {
            "当前会话绑定的模型通道暂时不可用。请稍后重试，或新建会话继续。"
        }
        "insufficient_points" => "可用点数不足，请补充点数或联系空间管理员。",
        "points_quota_exceeded" => "可用额度已用完，请调整额度、切换空间或联系空间管理员。",
        "points_balance_unavailable" => "点数余额暂时无法查询，请稍后重试。",
        "image_access_denied" => "该图片不属于当前账号或空间，请在当前空间重新上传。",
        "image_authorization_unavailable" => "图片归属暂时无法校验，请稍后重试。",
        "file_type_unsupported" => {
            "当前模型通道未启用此类附件输入，请更换支持该附件的模型，或重新添加原文件后重试。"
        }
        "file_local_fallback_failed" => {
            "模型无法直接读取附件，附件的本地副本恢复失败。请重新添加原文件后重试。"
        }
        _ => "请求失败，请稍后重试。",
    }
}
