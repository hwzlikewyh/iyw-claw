// 具体的图片准备和上游流超时先于 HTTP 状态及通用连接错误，避免触发无关网络诊断。
pub(super) fn classify(text: &str) -> Option<&'static str> {
    let has = |phrases: &[&str]| phrases.iter().any(|p| text.contains(p));
    if has(&[
        "stored input image is missing or invalid",
        "模型无法读取这张图片",
    ]) || failed_image_location(text)
    {
        return Some(message(
            "imageDownloadFailed",
            "模型无法读取这张图片。请重新附上对应的图片后再发送。",
        ));
    }
    if has(&[
        "image_resource_unavailable",
        "image_storage_unavailable",
        "stored input image is unavailable",
        "stored input image could not be read",
        "stored input image could not be resolved",
        "input image storage is unavailable",
        "input image storage is not configured",
        "stored images are unavailable",
        "inline image could not be stored",
        "image preparation exceeded the upstream wait budget",
        "服务暂时无法准备会话中的图片",
        "couldn’t prepare an image in this conversation",
    ]) {
        return Some(message(
            "imageResourceUnavailable",
            "服务暂时无法准备会话中的图片。请稍后重试，原会话和附件已保留。",
        ));
    }
    if matches!(text, "upstream_timeout" | "model_stream_interrupted upstream_timeout")
        || has(&[
            "upstream stream timed out waiting for content",
            "stream disconnected before completion: upstream_timeout",
            "stream disconnected before completion:upstream_timeout",
            "已连接模型服务，但等待回复内容超时",
            "the model service connected but timed out while waiting for content",
        ])
    {
        return Some(message(
            "upstreamStreamTimeout",
            "已连接模型服务，但等待回复内容超时。本轮未完成，可以稍后重试或切换模型。",
        ));
    }
    None
}

fn message(key: &str, chinese: &'static str) -> &'static str {
    crate::native_language::label("Folder", &["chat", "acpConnections", "backendErrors", key])
        .unwrap_or(chinese)
}

fn failed_image_location(raw: &str) -> bool {
    let Some((prefix, _)) = raw.split_once("failed to download image from ") else {
        return false;
    };
    let Some(location) = prefix.trim_end().strip_suffix(':') else {
        return false;
    };
    let Some((_, value)) = location.trim_end().rsplit_once("input[") else {
        return false;
    };
    let Some((index, part)) = value.split_once("].") else {
        return false;
    };
    let Some(number) = part
        .strip_prefix("output[")
        .or_else(|| part.strip_prefix("content["))
        .and_then(|part| part.strip_suffix(']'))
    else {
        return false;
    };
    [index, number]
        .iter()
        .all(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
}
