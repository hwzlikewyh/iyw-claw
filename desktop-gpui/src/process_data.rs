use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, PartialEq)]
pub struct Step {
    pub key: String,
    pub title: String,
    pub detail: String,
    pub status: String,
}

impl Step {
    fn new(key: String, title: &str, detail: &str, status: &str) -> Self {
        Self {
            key,
            title: title.into(),
            detail: detail.into(),
            status: status.into(),
        }
    }

    pub fn icon(&self) -> gpui_kit::assets::IconName {
        use gpui_kit::assets::IconName;
        let name = self
            .title
            .rsplit(['.', ':', '/'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match name.rsplit("__").next().unwrap_or_default() {
            "read" | "read_file" => IconName::FileText,
            "write" | "write_file" | "upload_iyw_file" => IconName::FilePlus,
            "edit" | "apply_patch" => IconName::FilePenLine,
            "list_directory" | "list_dir" | "list_files" | "ls" => IconName::FolderOpen,
            "glob" | "grep" | "websearch" | "search_iyw_capabilities" => IconName::Search,
            "browser_open" | "browser_read" | "webfetch" | "fetch_iyw_url" => IconName::AppWindow,
            "bash" | "exec_command" | "shell" => IconName::SquareTerminal,
            "skill" => IconName::BookOpen,
            _ if self.key.starts_with("thinking:") => IconName::Brain,
            _ => IconName::Wrench,
        }
    }

    pub fn live(snapshot: &Value) -> Vec<Self> {
        let calls: HashMap<_, _> = snapshot["active_tool_calls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|tool| Some((tool["id"].as_str()?, tool)))
            .collect();
        snapshot["live_message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter_map(|(index, block)| {
                if block["kind"] == "thinking" {
                    return Some(Self::new(
                        format!("thinking:{index}"),
                        "思考",
                        block["text"].as_str()?,
                        "",
                    ));
                }
                let id = block["tool_call_id"].as_str()?;
                let tool = calls.get(id)?;
                let title = tool["label"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("调用工具");
                let output = &tool["output"];
                let mut details = Vec::new();
                if !tool["input"].is_null() {
                    details.push(display_value(&tool["input"]));
                }
                if let Some(text) = output["content"].as_str().or(output["message"].as_str()) {
                    details.push(text.into());
                }
                if !output["value"].is_null() {
                    details.push(display_value(&output["value"]));
                }
                if let Some(text) = tool["content"].as_str().filter(|s| !s.is_empty()) {
                    if !details.iter().any(|entry| entry == text) {
                        details.push(text.into());
                    }
                }
                Some(Self::new(
                    format!("tool:{id}"),
                    title,
                    &details.join("\n\n"),
                    tool["status"].as_str().unwrap_or(""),
                ))
            })
            .collect()
    }

    pub fn historical(blocks: &[Value]) -> Vec<Self> {
        let mut rows: Vec<Self> = Vec::new();
        let mut calls: HashMap<&str, usize> = HashMap::new();
        for (index, block) in blocks.iter().enumerate() {
            let kind = block["type"].as_str().unwrap_or("");
            let id = block["tool_use_id"].as_str().filter(|id| !id.is_empty());
            if kind == "tool_use" {
                let key = id
                    .map(|id| format!("tool:{id}"))
                    .unwrap_or_else(|| format!("call:{index}"));
                if let Some(id) = id {
                    calls.insert(id, rows.len());
                }
                rows.push(Self::new(
                    key,
                    block["tool_name"].as_str().unwrap_or("调用工具"),
                    block["input_preview"].as_str().unwrap_or(""),
                    "completed",
                ));
            } else if kind == "tool_result" {
                let text = block["output_preview"].as_str().unwrap_or("");
                let status = if block["is_error"] == true {
                    "failed"
                } else {
                    "completed"
                };
                if let Some(row) = id.and_then(|id| calls.get(id)).map(|&slot| &mut rows[slot]) {
                    if !text.is_empty() {
                        if !row.detail.is_empty() {
                            row.detail.push_str("\n\n");
                        }
                        row.detail.push_str(text);
                    }
                    row.status = status.into();
                } else {
                    rows.push(Self::new(
                        format!("result:{index}"),
                        "工具结果",
                        text,
                        status,
                    ));
                }
            } else if kind == "thinking" {
                if let Some(text) = block["text"].as_str() {
                    rows.push(Self::new(format!("thinking:{index}"), "思考", text, ""));
                }
            }
        }
        rows
    }
}

fn display_value(value: &Value) -> String {
    value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| serde_json::to_string_pretty(value).unwrap_or_default())
}
