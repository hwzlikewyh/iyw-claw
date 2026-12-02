//! 仅改写用户输入和工具结果中的受管文档，保留其余消息及协议字段。
use std::{collections::BTreeMap, sync::LazyLock};

use regex::Regex;
use serde_json::{json, Value};

use super::{error::GatewayError, spool::Spool, spool_budget::SpoolWriter};

static REFERENCES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"fusion-file:(iyw-file-v1-[a-f0-9]{64}\.[a-f0-9]{64}\.[a-z0-9]{1,16})")
        .expect("valid managed file pattern")
});

pub(super) fn collect(body: Spool) -> Result<(Value, Vec<String>), GatewayError> {
    let mut value: Value = serde_json::from_reader(body.reader()?)
        .map_err(|_| GatewayError::input("Invalid attachment request JSON"))?;
    let mut ids = std::collections::BTreeSet::new();
    let mut references = 0;
    visit(&mut value, 0, &mut |text| {
        for capture in REFERENCES.captures_iter(text) {
            references += 1;
            ids.insert(capture[1].to_owned());
            if references > super::limits::MAX_IMAGES {
                return Err(GatewayError::input("Too many file references"));
            }
        }
        Ok(())
    })?;
    Ok((value, ids.into_iter().collect()))
}

pub(super) fn rewrite(
    mut value: Value,
    files: BTreeMap<String, String>,
) -> Result<Spool, GatewayError> {
    visit(&mut value, 0, &mut |text| {
        *text = REFERENCES
            .replace_all(text, |capture: &regex::Captures<'_>| {
                files
                    .get(&capture[1])
                    .cloned()
                    .unwrap_or_else(|| capture[0].to_owned())
            })
            .into_owned();
        Ok(())
    })?;
    let mut output = SpoolWriter::new()?;
    serde_json::to_writer(&mut output, &value)
        .map_err(|_| GatewayError::unavailable("Local attachment request could not be encoded"))?;
    Spool::from_file(output)
}

fn visit(
    value: &mut Value,
    depth: usize,
    text: &mut impl FnMut(&mut String) -> Result<(), GatewayError>,
) -> Result<(), GatewayError> {
    if depth > super::limits::MAX_JSON_DEPTH {
        return Err(GatewayError::input("File content nesting exceeds limit"));
    }
    match value {
        Value::String(value) => text(value)?,
        Value::Array(values) => {
            for value in values {
                visit(value, depth + 1, text)?;
            }
        }
        Value::Object(object) => visit_object(object, depth, text)?,
        _ => {}
    }
    Ok(())
}

fn visit_object(
    object: &mut serde_json::Map<String, Value>,
    depth: usize,
    text: &mut impl FnMut(&mut String) -> Result<(), GatewayError>,
) -> Result<(), GatewayError> {
    let role = object.get("role").and_then(Value::as_str);
    let kind = object
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if matches!(role, Some("assistant" | "system" | "developer"))
        || matches!(
            kind,
            "function_call" | "custom_tool_call" | "tool_use" | "custom_tool_use"
        )
    {
        return Ok(());
    }
    let is_text = matches!(kind, "input_text" | "text");
    if matches!(kind, "input_file" | "file" | "document") && visit_file(object, text)? {
        return Ok(());
    }
    if is_text {
        if let Some(Value::String(value)) = object.get_mut("text") {
            text(value)?;
        }
    }
    for key in ["input", "messages", "content", "output"] {
        if let Some(child) = object.get_mut(key) {
            visit(child, depth + 1, text)?;
        }
    }
    Ok(())
}

fn visit_file(
    object: &mut serde_json::Map<String, Value>,
    text: &mut impl FnMut(&mut String) -> Result<(), GatewayError>,
) -> Result<bool, GatewayError> {
    let source = object.get("file").or_else(|| object.get("source"));
    let id = object
        .get("file_id")
        .or_else(|| source?.get("file_id"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mut reference = format!("fusion-file:{id}");
    if !REFERENCES
        .find(&reference)
        .is_some_and(|found| found.as_str() == reference)
    {
        return Ok(false);
    }
    text(&mut reference)?;
    let kind = if object.get("type").and_then(Value::as_str) == Some("input_file") {
        "input_text"
    } else {
        "text"
    };
    object.clear();
    object.insert("type".into(), json!(kind));
    object.insert("text".into(), json!(reference));
    Ok(true)
}
