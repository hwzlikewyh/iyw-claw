use super::*;
use std::collections::HashMap;

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Receipt {
    artwork: Batch,
    ids: Vec<i64>,
    paths: Vec<String>,
    messages: Vec<String>,
    accepted: bool,
    delivery: bool,
    rejected: bool,
}
#[derive(PartialEq)]
pub(crate) enum Evidence {
    Present(String, Vec<String>),
    Image(String),
    Other(String),
    Result(String, Receipt),
}

#[derive(Default)]
pub(crate) struct Registration {
    pub(crate) artwork: Batch,
    ids: Vec<i64>,
    messages: Vec<String>,
    paths: Vec<String>,
    rejected: bool,
}

impl Registration {
    pub(crate) fn message(id: &str) -> Self {
        Self { messages: vec![id.to_owned()], ..Default::default() }
    }

    pub(crate) fn from_records<'a>(
        records: impl IntoIterator<Item = (&'a str, &'a [Evidence])>,
    ) -> Self {
        let mut result = Self::default();
        let mut calls = HashMap::new();
        let mut receipts = Vec::new();
        let mut record_ids = Vec::new();
        for (message, evidence) in records {
            record_ids.push(message.to_owned());
            for part in evidence {
                match part {
                    Evidence::Present(id, _) | Evidence::Image(id) | Evidence::Other(id) => {
                        calls.insert(id.as_str(), part);
                    }
                    Evidence::Result(id, receipt) => receipts.push((id.as_str(), receipt)),
                }
            }
        }
        for (id, receipt) in receipts {
            let call = calls.remove(id);
            if matches!(call, Some(Evidence::Image(_))) && !receipt.rejected {
                result.artwork.extend(&receipt.artwork);
            }
            let input_paths = match call {
                Some(Evidence::Present(_, paths)) => paths.as_slice(),
                Some(Evidence::Other(_)) => continue,
                Some(Evidence::Image(_)) if !receipt.delivery => continue,
                None if !receipt.accepted && !receipt.delivery => continue,
                _ => &[],
            };
            result.rejected |= receipt.rejected;
            result.ids.extend_from_slice(&receipt.ids);
            result.messages.extend_from_slice(&receipt.messages);
            if receipt.accepted || receipt.delivery {
                result.paths.extend_from_slice(&receipt.paths);
            } else {
                result.paths.extend_from_slice(input_paths);
            }
        }
        if result.messages.is_empty() {
            result.messages = record_ids;
        }
        result
    }

    pub(crate) fn has_references(&self) -> bool {
        !self.rejected && (!self.ids.is_empty() || !self.paths.is_empty())
    }

    pub(super) fn matches(&self, item: &Artifact, root: Option<&std::path::Path>) -> bool {
        if self.rejected {
            return false;
        }
        if !self.ids.is_empty() {
            return self.ids.contains(&item.id);
        }
        if let Some(message) = &item.message_id {
            return self.messages.contains(message);
        }
        self.paths.iter().any(|value| {
            let path = std::path::Path::new(value);
            let absolute = if path.is_absolute() {
                path.to_owned()
            } else if let Some(root) = root {
                root.join(path)
            } else {
                return false;
            };
            let target = std::path::Path::new(&item.path);
            if cfg!(windows) {
                absolute
                    .to_string_lossy()
                    .replace('\\', "/")
                    .eq_ignore_ascii_case(&item.path.replace('\\', "/"))
            } else {
                absolute == target
            }
        })
    }
}

pub(super) fn parsed(value: &Value) -> std::borrow::Cow<'_, Value> {
    let Some(encoded) = value.as_str() else {
        return std::borrow::Cow::Borrowed(value);
    };
    let mut current = serde_json::from_str::<Value>(encoded)
        .ok()
        .or_else(|| {
            encoded
                .lines()
                .rev()
                .find_map(|line| serde_json::from_str(line).ok())
        })
        .unwrap_or(Value::Null);
    for _ in 0..4 {
        let Some(decoded) = current.as_str().and_then(|s| serde_json::from_str(s).ok()) else {
            break;
        };
        current = decoded;
    }
    std::borrow::Cow::Owned(current)
}

pub(crate) fn evidence(blocks: &Value, message: &str) -> Vec<Evidence> {
    let mut unnamed = None;
    blocks
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, block)| {
            let id = block["tool_use_id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            match block["type"].as_str()? {
                "tool_use" => {
                    let id = id.unwrap_or_else(|| {
                        let key = format!("\0{message}/{index}");
                        unnamed = Some(key.clone());
                        key
                    });
                    Some(call(block, id.clone()).unwrap_or(Evidence::Other(id)))
                }
                "tool_result" => Some(Evidence::Result(
                    id.or_else(|| unnamed.take()).unwrap_or_default(),
                    receipt(block),
                )),
                _ => None,
            }
        })
        .collect()
}

fn call(block: &Value, id: String) -> Option<Evidence> {
    let name = block["tool_name"]
        .as_str()?
        .trim()
        .to_ascii_lowercase()
        .replace('-', "_");
    if name.ends_with("generate_iyw_image") {
        return Some(Evidence::Image(id));
    }
    if !name.ends_with("present_task_files") && !name.ends_with("invoke_iyw_capability") {
        return None;
    }
    let input = parsed(&block["input_preview"]);
    let args = parsed(
        input
            .get("arguments")
            .or_else(|| input.get("input"))
            .unwrap_or(&input),
    );
    if args.get("action").is_some_and(|s| s != "present") {
        return None;
    }
    if name.ends_with("invoke_iyw_capability")
        && input["capability_id"] != "iyw.artifacts.present.v1"
    {
        let nested = input
            .get("tool_name")
            .or_else(|| input.get("toolName"))
            .and_then(Value::as_str)?;
        if !nested
            .trim()
            .to_ascii_lowercase()
            .replace('-', "_")
            .ends_with("present_task_files")
        {
            return None;
        }
    }
    let files = input.get("files").unwrap_or(&args["files"]);
    Some(Evidence::Present(
        id,
        files
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
    ))
}

fn receipt(block: &Value) -> Receipt {
    let output = &block["output_preview"];
    let mut result = Receipt {
        artwork: Batch::read(output),
        rejected: block["is_error"] == true,
        ..Default::default()
    };
    if let Some(text) = output.as_str() {
        let lower = text.to_ascii_lowercase();
        if lower.contains("task artifact registration failed")
            || lower.contains("presented 0 task artifact(s)")
        {
            result.rejected = true;
            return result;
        }
        if !["accepted", "delivery", "messageId", "message_id"]
            .iter()
            .any(|key| text.contains(key))
        {
            return result;
        }
        if result.rejected {
            return result;
        }
    }
    let outer = parsed(output);
    let inner = parsed(&outer["result"]);
    for layer in [&*outer, &*inner] {
        read_layer(layer, &mut result);
        let structured = parsed(
            layer
                .get("structuredContent")
                .unwrap_or(&layer["structured_content"]),
        );
        read_layer(&structured, &mut result);
    }
    result
}

fn read_layer(layer: &Value, receipt: &mut Receipt) {
    if let Some(message) = layer
        .get("message_id")
        .or_else(|| layer.get("messageId"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        receipt.messages.push(message.into());
    }
    if let Some(items) = layer["accepted"].as_array() {
        receipt.accepted = true;
        receipt.rejected |= items.is_empty();
        for item in items {
            read_item(&parsed(item), receipt);
        }
    }
    let delivery = parsed(&layer["delivery"]);
    let item = parsed(&delivery["artifact"]);
    if item.is_object() {
        receipt.delivery = true;
        read_item(&item, receipt);
    }
}

fn read_item(item: &Value, receipt: &mut Receipt) {
    if let Some(id) = item["id"].as_i64().filter(|id| *id > 0) {
        receipt.ids.push(id);
    }
    if let Some(path) = item["path"].as_str() {
        receipt.paths.push(path.into());
    }
    if let Some(message) = item
        .get("message_id")
        .or_else(|| item.get("messageId"))
        .and_then(Value::as_str)
    {
        receipt.messages.push(message.into());
    }
}
