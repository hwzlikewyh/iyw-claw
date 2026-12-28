use crate::{
    tool_activity::{self, Kind},
    tool_sources::Sources,
};
use serde_json::Value;

#[derive(Clone, PartialEq)]
pub struct Step {
    pub key: String,
    pub title: String,
    pub detail: gpui_kit::SharedString,
    pub status: String,
    pub sources: Sources,
    pub compaction: bool,
    command: bool,
    kind: Kind,
    web: Option<bool>,
}

impl Step {
    pub(crate) fn new(key: String, title: &str, detail: &str, status: &str) -> Self {
        Self {
            key,
            title: title.into(),
            detail: detail.to_owned().into(),
            status: status.into(),
            sources: Sources::default(),
            compaction: false,
            command: false,
            kind: Kind::Other,
            web: None,
        }
    }
    pub(crate) fn tool(
        key: String,
        (name, input, meta): (&str, &Value, &Value),
        status: &str,
    ) -> Self {
        let (kind, title) = tool_activity::title(name, input, meta);
        let mut step = Self::new(key, &title, "", status);
        step.kind = kind;
        step.command = matches!(
            tool_activity::bare(name).as_str(),
            "exec_command" | "bash" | "shell"
        );
        let marker = &meta["contextCompaction"];
        step.compaction = marker == true || marker["version"].as_u64().is_some_and(|v| v >= 1);
        if step.compaction {
            step.title = "上下文已压缩".into();
        }

        step.web = match tool_activity::bare(name).as_str() {
            "websearch" => Some(false),
            "webfetch" => Some(true),
            _ => None,
        };
        if step.web == Some(true) {
            if let Some(url) = tool_activity::field(input, &["url"], 0) {
                step.sources.link("", &url);
            }
        }
        step
    }
    pub fn icon(&self) -> gpui_kit::assets::IconName {
        if self.thinking() {
            gpui_kit::assets::IconName::Brain
        } else {
            self.kind.icon()
        }
    }
    pub fn thinking(&self) -> bool {
        self.key.starts_with("thinking:")
    }
    pub fn text(&self) -> bool {
        self.key.starts_with("text:")
    }
    pub fn call(&self) -> bool {
        self.key.starts_with("tool:") || self.key.starts_with("call:")
    }
    pub fn expandable(&self) -> bool {
        (self.thinking() && !self.detail.is_empty())
            || (!self.sources.links.is_empty() || !self.sources.excerpt.is_empty())
    }
    pub(crate) fn compact_result(&self, result: &mut Self) -> usize {
        // 网页结果需要在后续合并时提取来源。命令只需保留退出状态，成果另有独立的结构化记录。
        if self.web.is_some() || result.detail.is_empty() {
            return 0;
        }
        if self.command && exit_code(&result.detail).is_some_and(|code| code != 0) {
            result.status = "failed".into();
        }
        let bytes = result.detail.len();
        result.detail = Default::default();
        bytes
    }

    pub fn finish(&mut self, result: &Self) {
        self.status.clone_from(&result.status);
        self.apply_output(&result.detail);
    }
    fn apply_output(&mut self, raw: &str) {
        if self.command && !raw.is_empty() && exit_code(raw).is_some_and(|code| code != 0) {
            self.status = "failed".into();
        }
        if self.status == "failed" {
            self.sources = Sources::default();
        } else if let Some(fetch) = self.web {
            self.sources.read(raw, fetch);
        }
    }
    pub fn live_call(id: &str, tool: &Value) -> Self {
        let label = tool["label"].as_str().unwrap_or("调用工具");
        let mut step = Self::tool(
            format!("tool:{id}"),
            (label, &tool["input"], &tool["meta"]),
            tool["status"].as_str().unwrap_or("pending"),
        );
        let output = &tool["output"];
        if let Some(text) = output["content"].as_str().or(output["message"].as_str()) {
            step.apply_output(text);
        } else if !output["value"].is_null() {
            step.apply_output(&output["value"].to_string());
        } else if let Some(text) = tool["content"].as_str() {
            step.apply_output(text);
        }
        step
    }
}

fn exit_code(raw: &str) -> Option<i64> {
    let value = serde_json::from_str::<Value>(raw).ok();
    if let Some(code) = value.as_ref().and_then(|v| v["exit_code"].as_i64()) {
        return Some(code);
    }
    let header = value
        .as_ref()
        .and_then(|v| v["formatted_output"].as_str())
        .unwrap_or(raw);
    for line in header.lines().map(str::trim).filter(|s| !s.is_empty()) {
        let line = line.to_ascii_lowercase();
        if let Some(number) = line
            .strip_prefix("process exited with code ")
            .or_else(|| line.strip_prefix("exit code:"))
            .or_else(|| line.strip_prefix("exit code="))
        {
            return number.trim().parse().ok();
        }
        if ![
            "chunk id:",
            "wall time:",
            "original token count:",
            "total output lines:",
            "process running with session id ",
        ]
        .iter()
        .any(|s| line.starts_with(s))
        {
            break;
        }
    }
    None
}
