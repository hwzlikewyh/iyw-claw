use serde_json::Value;

pub(crate) const UNKNOWN: &str = "社媒查询未返回确定结果，请查看调用记录，不会自动重试";
pub(crate) const SIZE: &str = "单页结果过大，请缩小查询范围后再运行";
pub(crate) const FORMAT: &str = "社媒工具未返回可识别的数据";
const ACCOUNT: &str = "账号查询失败（400），请核对账号或改用完整主页、账号标识";
const SEARCH: &str = "平台搜索失败（400），请核对关键词，或改用跟踪账号、指定帖子";
const MISSING: &str = "平台找不到这条内容，请核对原帖是否可见";
const DECLINED: &str = "平台未接受本次请求，请核对账号、原帖链接或分页条件";
const LIMITED: &str = "平台限制了查询频率，请稍后再试";
const DENIED: &str = "当前账号无权读取该平台，请核对登录和数据源授权";
const UNAVAILABLE: &str = "平台服务暂不可用，请先核对调用记录";
const CHANGED: &str = "工具参数已变化，请核对数据源后再运行";

// 只跳过有确定结论的单页，不重放。未知、授权和服务级异常均停止派发。
pub(crate) fn isolated(reason: &str) -> bool {
    matches!(
        reason,
        ACCOUNT | SEARCH | MISSING | DECLINED | SIZE | FORMAT
    )
}

const MAX_CODE_LEN: usize = 64;

fn entry(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if s.len() <= MAX_CODE_LEN => Some(s.trim().to_ascii_uppercase()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

// HTTP 200 / completed 不能覆盖业务错误。只检查协议外层，不匹配帖子或评论正文。
fn codes(data: &Value, directory: &Value) -> Vec<String> {
    let fault = &data["error"];
    [
        &fault["upstream_code"],
        &fault["code"],
        &fault["http_status"],
        &fault["status"],
        fault,
        &directory["code"],
        &directory["http_status"],
        &data["code"],
        &data["status_code"],
        &data["status"],
        &data["http_status"],
    ]
    .into_iter()
    .filter_map(entry)
    .collect()
}

pub(super) fn failure(
    request: &Value,
    data: &Value,
    (directory, rejected): (&Value, bool),
) -> Option<&'static str> {
    let codes = codes(data, directory);
    let has = |values: &[&str]| codes.iter().any(|s| values.contains(&s.as_str()));
    if let Some(reason) = service_failure(data, &codes) {
        return Some(reason);
    }
    if has(&["RESULT_TOO_LARGE"]) {
        return Some(SIZE);
    }
    if has(&["TOOL_CHANGED"]) {
        return Some(CHANGED);
    }
    let status = codes
        .iter()
        .filter_map(|s| s.parse::<u16>().ok())
        .find(|n| (400..=499).contains(n));
    let blocked = rejected || failed(data, directory);
    match status {
        Some(400) if request["action"] == "resolve" => Some(ACCOUNT),
        Some(400) if request["action"] == "search" => Some(SEARCH),
        Some(400 | 422) => Some(DECLINED),
        Some(404) => Some(MISSING),
        _ if has(&["INVALID_ARGUMENTS"]) => Some(CHANGED),
        _ if blocked || status.is_some() => Some(UNKNOWN),
        _ => None,
    }
}

fn failed(data: &Value, directory: &Value) -> bool {
    let error = &data["error"];
    let flagged = !error.is_null() && error != false && error != 0 && error != "";
    flagged
        || data["isError"] == true
        || data["success"] == false
        || data["ok"] == false
        || data["http_error"] == true
        || directory["execution_status"] == "unknown"
        || matches!(
            entry(&data["status"]).as_deref(),
            Some("ERROR" | "FAILED" | "FAILURE")
        )
}

fn service_failure(data: &Value, codes: &[String]) -> Option<&'static str> {
    let has = |values: &[&str]| codes.iter().any(|s| values.contains(&s.as_str()));
    if has(&[
        "402",
        "QUOTA_REQUIRED",
        "INSUFFICIENT_QUOTA",
        "QUOTA_EXCEEDED",
    ]) {
        return Some("暂不可用");
    }
    if data["unauthorized"] == true || has(&["401", "403", "UNAUTHORIZED", "FORBIDDEN"]) {
        return Some(DENIED);
    }
    if data["rate_limited"] == true || has(&["429", "RATE_LIMITED"]) {
        return Some(LIMITED);
    }
    if has(&["UPSTREAM_UNAVAILABLE", "GATEWAY_BUSY"])
        || codes
            .iter()
            .any(|s| matches!(s.parse::<u16>(), Ok(500..=599)))
    {
        return Some(UNAVAILABLE);
    }
    if has(&["EXECUTION_UNKNOWN", "RESPONSE_INTERRUPTED"]) {
        return Some(UNKNOWN);
    }
    if has(&["NOT_FOUND_OR_FORBIDDEN"]) && !has(&["404"]) {
        return Some(DENIED);
    }
    None
}
