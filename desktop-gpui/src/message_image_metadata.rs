use super::*;

impl Picture {
    pub(crate) fn tool_result(block: &Value) -> Vec<Arc<Self>> {
        if let Some(picture) = metadata(&block["output_preview"]) {
            return vec![picture];
        }
        block["images"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|image| {
                image["mime_type"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("image/"))
                    && ["uri", "data"]
                        .iter()
                        .any(|field| image[*field].as_str().is_some_and(|s| !s.is_empty()))
            })
            .map(Picture::read)
            .collect()
    }
}

pub(super) fn metadata(value: &Value) -> Option<Arc<Picture>> {
    if value["type"] == "iyw_claw_display_image" {
        let name = value["name"].as_str()?.trim();
        if name.is_empty()
            || !value["mime_type"].as_str()?.starts_with("image/")
            || value["uri"].as_str()?.trim().is_empty()
        {
            return None;
        }
        if !value["caption"].is_null() && !value["caption"].is_string() {
            return None;
        }
        if !value["source_kind"].is_null()
            && !matches!(value["source_kind"].as_str(), Some("file" | "url"))
        {
            return None;
        }
        let mut picture = Picture::read(value);
        if let Some(p) = Arc::get_mut(&mut picture) {
            p.name = name.into();
            p.caption = value["caption"].as_str().unwrap_or_default().into();
        }
        return Some(picture);
    }
    match value {
        // 大部分工具只返回文本。只解析可能携带展示图片的 JSON，保留 Unicode 转义写法。
        Value::String(text) if text.contains("iyw_claw_display_image") || text.contains("\\u") => {
            serde_json::from_str::<Value>(text).ok().as_ref().and_then(metadata)
        }
        Value::Array(values) => values.iter().find_map(metadata),
        Value::Object(fields) => [
            "result",
            "Ok",
            "ok",
            "structuredContent",
            "structured_content",
            "content",
            "text",
        ]
        .into_iter()
        .find_map(|key| fields.get(key).and_then(metadata)),
        _ => None,
    }
}
