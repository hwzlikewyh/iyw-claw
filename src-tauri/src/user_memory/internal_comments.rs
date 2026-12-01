use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

/// 在分段、截断和平台格式化之前移除宿主批注，保留其余原文。
pub(crate) fn visible_text(input: &str) -> Cow<'_, str> {
    static OPEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"<!--\s*IYW_CLAW_[A-Za-z0-9_]*").expect("internal comment prefix")
    });
    if !input.contains("<!--") {
        return Cow::Borrowed(input);
    }
    let mut remaining = input;
    let mut output = String::new();
    while let Some(open) = OPEN.find(remaining) {
        output.push_str(&remaining[..open.start()]);
        let payload = remaining[open.end()..].trim_start();
        // JSON 字符串自身可以包含 "-->"。完整读取对象后才查找注释结尾。
        let tail = if payload.starts_with('{') {
            let mut json =
                serde_json::Deserializer::from_str(payload).into_iter::<serde::de::IgnoredAny>();
            if !matches!(json.next(), Some(Ok(_))) {
                return Cow::Owned(output);
            }
            &payload[json.byte_offset()..]
        } else {
            payload
        };
        let Some((_, rest)) = tail.split_once("-->") else {
            return Cow::Owned(output);
        };
        remaining = rest;
    }
    if remaining.len() == input.len() {
        return Cow::Borrowed(input);
    }
    output.push_str(remaining);
    Cow::Owned(output)
}
