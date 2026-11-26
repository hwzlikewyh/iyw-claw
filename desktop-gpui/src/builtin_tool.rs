use crate::tool_activity::field;
use serde_json::Value;

fn catalog() -> &'static Value {
    static DATA: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/tool-display.json")).expect("原前端工具名称表")
    })
}
fn canonical(name: &str) -> String {
    name.trim()
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}
pub(crate) fn resolve(name: &str, input: &Value, meta: &Value) -> Option<(String, String)> {
    let data = catalog();
    let capability = field(input, &["capability_id"], 0);
    let resolved = capability
        .as_deref()
        .and_then(|id| data["capabilities"][id].as_str());
    let canonical = canonical(name);
    let matched = resolved.or_else(|| {
        data["labels"]
            .as_object()?
            .keys()
            .find(|key| canonical == **key || canonical.ends_with(&format!("_{key}")))
            .map(String::as_str)
    })?;
    let dynamic = dynamic_name(
        capability.as_deref().filter(|_| resolved.is_none()),
        input,
        meta,
    );
    let label = data["labels"][matched].as_str().unwrap_or("调用工具");
    let title = dynamic.as_ref().map_or_else(
        || label.to_owned(),
        |name| {
            if matched == "read_iyw_capability" {
                format!("{label}: {name}")
            } else {
                data["labels"]["dynamicCapability"]
                    .as_str()
                    .unwrap_or("调用 {name}")
                    .replace("{name}", name)
            }
        },
    );
    let title = if canonical.ends_with("read_iyw_capability") {
        dynamic
            .or_else(|| (matched != "read_iyw_capability").then_some(title.clone()))
            .map(|name| format!("查看“{name}”的工具用法"))
            .unwrap_or(title)
    } else {
        title
    };
    Some((matched.into(), title))
}
fn readable_remote(text: &str) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= 80
        && !text.to_ascii_lowercase().contains("iyw-claw-builtin")
        && !text.starts_with("iyw.remote.")
        && !text.chars().any(char::is_control)
}
fn readable_identifier(text: &str, limit: usize) -> Option<String> {
    if text.len() > 80 {
        return None;
    }
    let words = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| {
            !s.is_empty()
                && *s != "iyw"
                && !s
                    .strip_prefix('v')
                    .is_some_and(|v| v.chars().all(|c| c.is_ascii_digit()))
        })
        .collect::<Vec<_>>();
    (!words.is_empty()).then(|| words[words.len().saturating_sub(limit)..].join(" "))
}
fn dynamic_name(capability: Option<&str>, input: &Value, meta: &Value) -> Option<String> {
    let id = capability?;
    if id.starts_with("iyw.remote.") {
        let display = &meta["iyw.toolDisplay"];
        (display["capability_id"] == id)
            .then(|| display["name"].as_str())
            .flatten()
            .filter(|s| readable_remote(s))
            .map(str::to_owned)
    } else {
        field(input, &["tool_name", "toolName", "name", "operation"], 0)
            .and_then(|s| readable_identifier(&s, 3))
            .or_else(|| readable_identifier(id, 2))
    }
}
