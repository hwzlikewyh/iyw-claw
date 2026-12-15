use serde_json::Value;

use super::ImageResult;

pub(super) const TERMINAL: [&str; 3] = ["succeeded", "failed", "canceled"];
const IMAGE_FIELDS: &[&str] = &["images", "imageUrls", "resultImages"];

pub(super) fn is_layer_operation(kind: &str) -> bool {
    matches!(kind, "split-layers" | "separate-layers")
}

pub(super) fn preserve_images(previous: &[String], images: &mut Vec<String>) {
    let mut combined = previous.to_vec();
    for image in images.drain(..) {
        if !combined.contains(&image) {
            combined.push(image);
        }
    }
    *images = combined;
}

pub(super) fn redact_credentials(value: &mut Value) {
    match value {
        Value::Object(object) => {
            object.retain(|key, _| {
                !matches!(
                    key.to_ascii_lowercase().as_str(),
                    "token"
                        | "tokeninfo"
                        | "authorization"
                        | "cookie"
                        | "refreshtoken"
                        | "accesstoken"
                        | "access_token"
                        | "securitytoken"
                        | "accesskeyid"
                        | "accesskeysecret"
                        | "ststoken"
                        | "secret"
                        | "password"
                )
            });
            object.values_mut().for_each(redact_credentials);
        }
        Value::Array(items) => items.iter_mut().for_each(redact_credentials),
        _ => {}
    }
}

pub(super) fn result_from_value(
    operation: &str,
    value: Value,
    task_id: Option<String>,
) -> ImageResult {
    let images = extract_urls(&value);
    image_result(operation, (&value, task_id), images)
}

pub(super) fn layer_result(operation: &str, value: Value, task_id: Option<String>) -> ImageResult {
    // 显式图层数组优先于合成预览。上游数组的下标决定堆叠顺序。
    let mut images = Vec::new();
    collect_result_urls(&value, &mut images, &["layers"]);
    if images.is_empty() {
        collect_result_urls(&value, &mut images, &["layerUrls"]);
    }
    let explicit = !images.is_empty();
    if !explicit {
        collect_result_urls(&value, &mut images, IMAGE_FIELDS);
    }
    let mut seen = std::collections::HashSet::new();
    images.retain(|url| seen.insert(url.clone()));
    let mut result = image_result(operation, (&value, task_id), images);
    if explicit {
        result.metadata["explicit_layers"] = Value::Bool(true);
    }
    let status = layer_status(&value, &result);
    result.metadata["status"] = Value::from(status.clone());
    result.status = status;
    result
}

fn layer_status(value: &Value, result: &ImageResult) -> String {
    let progress = [value.get("data"), Some(value)]
        .into_iter()
        .flatten()
        .find(|v| {
            v.get("status").is_some_and(Value::is_string)
                || v.get("process").is_some_and(Value::is_i64)
        });
    let Some(data) = progress else {
        if result.task_id.is_none() && !result.images.is_empty() {
            return "succeeded".into();
        }
        return result.status.clone();
    };
    match status_from_object(data).as_str() {
        "success" | "completed" | "done" => "succeeded",
        "failure" | "error" => "failed",
        "cancelled" => "canceled",
        other => other,
    }
    .to_string()
}

fn image_result(
    operation: &str,
    (value, task_id): (&Value, Option<String>),
    images: Vec<String>,
) -> ImageResult {
    let status = normalize_status(value);
    let task_id = task_id.or_else(|| find_task_id(value));
    ImageResult {
        operation: operation.to_string(),
        status: status.clone(),
        task_id: task_id.clone(),
        images,
        metadata: serde_json::json!({
            "status": status,
            "task_id": task_id,
        }),
    }
}

pub(super) fn extract_urls(value: &Value) -> Vec<String> {
    let mut urls = Vec::new();
    collect_result_urls(value, &mut urls, IMAGE_FIELDS);
    urls.sort();
    urls.dedup();
    urls
}

fn collect_result_urls(value: &Value, urls: &mut Vec<String>, fields: &[&str]) {
    let Some(object) = value.as_object() else {
        return;
    };
    for &key in fields {
        if let Some(images) = object.get(key) {
            collect_image_values(images, urls);
        }
    }
    for key in ["data", "result", "runs", "tasks", "modules"] {
        if let Some(nested) = object.get(key) {
            collect_nested_results(nested, urls, fields);
        }
    }
}

fn collect_nested_results(value: &Value, urls: &mut Vec<String>, fields: &[&str]) {
    match value {
        Value::Object(_) => collect_result_urls(value, urls, fields),
        Value::Array(values) => values
            .iter()
            .for_each(|item| collect_result_urls(item, urls, fields)),
        _ => {}
    }
}

fn collect_image_values(value: &Value, urls: &mut Vec<String>) {
    match value {
        Value::String(value) => push_url(value, urls),
        Value::Array(values) => values
            .iter()
            .for_each(|item| collect_image_values(item, urls)),
        Value::Object(value) => {
            for key in ["url", "image", "imageUrl"] {
                if let Some(url) = value.get(key).and_then(Value::as_str) {
                    push_url(url, urls);
                }
            }
        }
        _ => {}
    }
}

fn push_url(value: &str, urls: &mut Vec<String>) {
    if let Ok(url) = clean_url(value) {
        urls.push(url);
    }
}

pub(super) fn normalize_status(value: &Value) -> String {
    let value = value
        .get("data")
        .filter(|value| value.is_object())
        .unwrap_or(value);
    status_from_object(value)
}

fn status_from_object(value: &Value) -> String {
    if let Some(status) = value.get("status").and_then(Value::as_str) {
        return status.to_ascii_lowercase();
    }
    match value.get("process").and_then(Value::as_i64) {
        Some(10) => "succeeded",
        Some(20 | 30) => "failed",
        Some(0 | 1) => "queued",
        _ => "running",
    }
    .to_string()
}

pub(super) fn find_task_id(value: &Value) -> Option<String> {
    value
        .get("data")
        .and_then(task_id_field)
        .or_else(|| task_id_field(value))
}

fn task_id_field(nested: &Value) -> Option<String> {
    ["taskId", "task_id"]
        .iter()
        .find_map(|key| match nested.get(*key)? {
            Value::String(id) if !id.trim().is_empty() => Some(id.clone()),
            Value::Number(id) if id.is_u64() => Some(id.to_string()),
            _ => None,
        })
}

pub(super) fn clean_url(value: &str) -> Result<String, rmcp::ErrorData> {
    let mut url = reqwest::Url::parse(value)
        .map_err(|_| rmcp::ErrorData::internal_error("result image URL is invalid", None))?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(rmcp::ErrorData::internal_error(
            "result image URL is not a public HTTPS URL",
            None,
        ));
    }
    url.set_fragment(None);
    Ok(url.to_string())
}
