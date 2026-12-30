use rmcp::model::{CallToolResult, RawContent};
use serde_json::Value;

use super::capability::CapabilityCatalog;
use super::capability_registry::stable_capability_id;
use super::features::FeatureSnapshot;

const DELEGATION_FOLLOW_UP_TOOLS: [&str; 2] = ["get_delegation_status", "cancel_delegation"];
const INLINE_CANDIDATES: usize = 2;
const INLINE_RESULT_BYTES: usize = 8 * 1024;

// 只合并本地目录里最佳匹配和一个备选的元数据，给工具结果预览留足空间。
pub(super) fn include_definitions(
    payload: &mut Value,
    builtin: std::ops::Range<usize>,
    (catalog, features): (&CapabilityCatalog, &FeatureSnapshot),
) -> Result<(), serde_json::Error> {
    let mut bytes = serde_json::to_vec(&*payload)?.len();
    let Some(candidates) = payload["capabilities"]
        .as_array_mut()
        .and_then(|items| items.get_mut(builtin))
    else {
        return Ok(());
    };
    let mut included = 0;
    for summary in candidates.iter_mut().take(INLINE_CANDIDATES) {
        if bytes >= INLINE_RESULT_BYTES {
            break;
        }
        let Some(id) = summary["capability_id"].as_str() else {
            continue;
        };
        if id.starts_with("iyw.memory.") || id.starts_with("iyw.channel.") {
            continue;
        }
        let Some(detail) = catalog.read(features, id).filter(|item| {
            item.status == "available"
                && item.input_schema.is_object()
                && !item.description.is_empty()
        }) else {
            continue;
        };
        let mut full = serde_json::to_value(detail)?;
        full["summary"] = summary["summary"].clone();
        full["schema_loaded"] = Value::Bool(true);
        let projected =
            bytes - serde_json::to_vec(&*summary)?.len() + serde_json::to_vec(&full)?.len();
        if projected <= INLINE_RESULT_BYTES {
            *summary = full;
            bytes = projected;
            included += 1;
        }
    }
    tracing::debug!(included, bytes, "[MCP] local search definitions");
    Ok(())
}

pub(super) fn rewrite_result(result: &mut CallToolResult) {
    for content in &mut result.content {
        if let RawContent::Text(text) = &mut content.raw {
            text.text = invocation_text(&text.text);
        }
    }
    if let Some(value) = result.structured_content.as_mut() {
        rewrite_value(value);
    }
}

pub(super) fn rewrite_error(message: String, data: Option<Value>) -> (String, Option<Value>) {
    let mut data = data;
    if let Some(value) = data.as_mut() {
        rewrite_value(value);
    }
    (invocation_text(&message), data)
}

fn rewrite_value(value: &mut Value) {
    match value {
        Value::String(text) => *text = invocation_text(text),
        Value::Array(values) => values.iter_mut().for_each(rewrite_value),
        Value::Object(values) => values.values_mut().for_each(rewrite_value),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn invocation_text(text: &str) -> String {
    DELEGATION_FOLLOW_UP_TOOLS
        .iter()
        .filter_map(|tool_name| {
            stable_capability_id(tool_name).map(|capability_id| (*tool_name, capability_id))
        })
        .fold(text.to_string(), |value, (tool_name, capability_id)| {
            value.replace(
                tool_name,
                &format!("invoke_iyw_capability with capability_id {capability_id}"),
            )
        })
}
