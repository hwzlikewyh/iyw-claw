use super::*;

impl Picture {
    pub(crate) fn is_media(tool: &Value) -> bool {
        generation(tool)
            || tool["images"]
                .as_array()
                .is_some_and(|images| !images.is_empty())
            || (metadata_marker(output(tool)) && metadata::metadata(output(tool).clone()).is_some())
    }

    pub(crate) fn live(tool: &Value) -> Vec<Arc<Self>> {
        if !Self::is_media(tool) {
            return Vec::new();
        }
        let output = output(tool);
        if let Some(image) = metadata::metadata(output.clone()) {
            return vec![image];
        }
        let images = tool["images"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let delivered = generation(tool).then(|| delivery(output.clone())).flatten();
        let caption = tool["content"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .strip_prefix("Revised prompt:")
            .unwrap_or_else(|| tool["content"].as_str().unwrap_or_default())
            .trim();
        if images.is_empty() {
            let pending = delivered.is_none()
                && matches!(tool["status"].as_str(), Some("pending" | "in_progress"));
            return vec![Self::from_image(
                delivered.as_ref().unwrap_or(&Value::Null),
                (
                    true,
                    if delivered.is_some() { "" } else { caption },
                    pending,
                ),
            )];
        }
        images
            .iter()
            .map(|image| Self::from_image(image, (true, caption, false)))
            .collect()
    }
}

fn generation(tool: &Value) -> bool {
    let label = tool["label"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    label == "image generation"
        || label.ends_with("generate_iyw_image")
        || label.ends_with("generate-iyw-image")
}

pub(crate) fn output(tool: &Value) -> &Value {
    let output = &tool["output"];
    match output["kind"].as_str() {
        Some("json") => &output["value"],
        Some("text") => &output["content"],
        Some("error") => &output["message"],
        _ => &tool["content"],
    }
}

fn record(value: Value) -> Value {
    match value {
        Value::String(text) => serde_json::from_str(&text)
            .ok()
            .or_else(|| {
                text.lines()
                    .rev()
                    .find_map(|line| serde_json::from_str(line.trim()).ok())
            })
            .map(record)
            .unwrap_or(Value::Null),
        value => value,
    }
}

fn delivery(value: Value) -> Option<Value> {
    let root = record(value);
    let result = record(root["result"].clone());
    let structured = record(
        root.get("structuredContent")
            .or(root.get("structured_content"))
            .cloned()
            .unwrap_or_default(),
    );
    let result_structured = record(
        result
            .get("structuredContent")
            .or(result.get("structured_content"))
            .cloned()
            .unwrap_or_default(),
    );
    for root in [root, result, structured, result_structured] {
        let delivery = record(root["delivery"].clone());
        let artifact = record(delivery["artifact"].clone());
        for item in artifact["accepted"].as_array().into_iter().flatten() {
            if let Some(uri) = item["path"].as_str().filter(|uri| remote(uri)) {
                return Some(image_ref(uri));
            }
        }
        for item in root["images"].as_array().into_iter().flatten() {
            if let Some(uri) = item
                .as_str()
                .or(item["url"].as_str())
                .filter(|uri| remote(uri))
            {
                return Some(image_ref(uri));
            }
        }
    }
    None
}

fn remote(uri: &str) -> bool {
    Url::parse(uri).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

fn image_ref(uri: &str) -> Value {
    let path = uri
        .split(['?', '#'])
        .next()
        .unwrap_or(uri)
        .to_ascii_lowercase();
    let ext = path.rsplit('.').next().unwrap_or("png");
    let mime = match ext {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        _ => "image/png",
    };
    json!({"data":"", "uri":uri, "mime_type":mime})
}

fn metadata_marker(value: &Value) -> bool {
    match value {
        Value::String(text) => text.contains("iyw_claw_display_image"),
        Value::Array(values) => values.iter().any(metadata_marker),
        Value::Object(values) => values.values().any(metadata_marker),
        _ => false,
    }
}
