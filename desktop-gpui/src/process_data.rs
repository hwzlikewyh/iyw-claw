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
    pub(crate) fn new(key: String, title: &str, detail: &str, status: &str) -> Self {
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
                if crate::message_image::Picture::is_media(tool) {
                    return None;
                }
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

    pub fn finish(&mut self, result: &Step) {
        if !result.detail.is_empty() {
            if !self.detail.is_empty() {
                self.detail.push_str("\n\n");
            }
            self.detail.push_str(&result.detail);
        }
        self.status.clone_from(&result.status);
    }
}

fn display_value(value: &Value) -> String {
    value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| serde_json::to_string_pretty(value).unwrap_or_default())
}
