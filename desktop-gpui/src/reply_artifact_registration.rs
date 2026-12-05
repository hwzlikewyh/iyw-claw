use super::*;
pub(crate) fn registered_ids(blocks: &Value) -> Vec<i64> {
    let mut ids = Vec::new();
    for block in blocks.as_array().into_iter().flatten() {
        if block["type"] != "tool_result" {
            continue;
        }
        if let Some(output) = block["output_preview"].as_str() {
            if output.contains("Task artifact registration failed:")
                || output.contains("Presented 0 task artifact(s)")
            {
                continue;
            }
            let parsed = serde_json::from_str::<Value>(output).ok().or_else(|| {
                output
                    .lines()
                    .rev()
                    .find_map(|line| serde_json::from_str(line).ok())
            });
            if let Some(value) = parsed {
                collect(&value, &mut ids, 0);
            }
        }
    }
    ids.sort_unstable();
    ids.dedup();
    ids
}
fn collect(value: &Value, ids: &mut Vec<i64>, depth: u8) {
    if depth > 4 {
        return;
    }
    if let Some(encoded) = value.as_str() {
        if let Ok(value) = serde_json::from_str::<Value>(encoded) {
            collect(&value, ids, depth + 1);
        }
        return;
    }
    for item in value["accepted"].as_array().into_iter().flatten() {
        if let Some(id) = item["id"].as_i64().filter(|v| *v > 0) {
            ids.push(id);
        }
    }
    if let Some(id) = value["delivery"]["artifact"]["id"]
        .as_i64()
        .filter(|v| *v > 0)
    {
        ids.push(id);
    }
    for key in ["result", "structuredContent", "structured_content"] {
        if !value[key].is_null() {
            collect(&value[key], ids, depth + 1);
        }
    }
}
