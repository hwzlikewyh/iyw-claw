use gpui_kit::assets::IconName;
use serde_json::Value;
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Read,
    Write,
    Edit,
    Folder,
    Search,
    Fetch,
    Command,
    Skill,
    Other,
}

impl Kind {
    pub fn icon(self) -> IconName {
        match self {
            Self::Read => IconName::FileText,
            Self::Write => IconName::FilePlus,
            Self::Edit => IconName::FilePenLine,
            Self::Folder => IconName::FolderOpen,
            Self::Search => IconName::Search,
            Self::Fetch => IconName::AppWindow,
            Self::Command => IconName::SquareTerminal,
            Self::Skill => IconName::BookOpen,
            Self::Other => IconName::Wrench,
        }
    }
    fn label(self, target: &str) -> String {
        match self {
            Self::Read => format!("查看 {target} 文件"),
            Self::Write => format!("写入 {target}"),
            Self::Edit => format!("修改 {target}"),
            Self::Folder => format!("打开 {target} 文件夹"),
            Self::Search => format!("搜索 {target}"),
            Self::Fetch => format!("读取 {target} 网页"),
            Self::Command => format!("运行 {target}"),
            Self::Skill => format!("查看 {target} 使用说明"),
            Self::Other => target.into(),
        }
    }
}

pub fn bare(name: &str) -> String {
    name.rsplit("__")
        .next()
        .unwrap_or(name)
        .rsplit(['.', ':', '/'])
        .next()
        .unwrap_or(name)
        .trim()
        .to_ascii_lowercase()
}

pub fn title(name: &str, input: &Value, meta: &Value) -> (Kind, String) {
    let builtin = crate::builtin_tool::resolve(name, input, meta);
    let tool = builtin
        .as_ref()
        .map(|v| v.0.clone())
        .unwrap_or_else(|| bare(name));
    let kind = match tool.as_str() {
        "read" | "read_file" => Kind::Read,
        "write" | "write_file" | "upload_iyw_file" => Kind::Write,
        "edit" | "apply_patch" => Kind::Edit,
        "ls" | "list_dir" | "list_files" | "list_directory" => Kind::Folder,
        "search_iyw_capabilities" | "rg" | "glob" | "grep" | "websearch" => Kind::Search,
        "webfetch" | "browser_open" | "browser_read" | "browser_snapshot" | "fetch_iyw_url" => {
            Kind::Fetch
        }
        "exec_command" | "bash" | "shell" => Kind::Command,
        "skill" => Kind::Skill,
        _ => Kind::Other,
    };
    let command = (kind == Kind::Command)
        .then(|| command_activity(input))
        .flatten();
    let kind = command.as_ref().map_or(kind, |(kind, _)| *kind);
    if bare(name) == "read_iyw_capability" {
        if let Some((_, title)) = &builtin {
            return (kind, title.clone());
        }
    }
    let natural = field(input, &["description", "display_title"], 0).filter(|s| natural(s));
    if let Some(label) = natural {
        return (
            kind,
            label
                .trim_start_matches("正在")
                .trim_start_matches("准备")
                .trim()
                .into(),
        );
    }
    if let Some((_, target)) = command {
        return (kind, kind.label(&target));
    }
    let label = target(kind, input)
        .map(|target| match tool.as_str() {
            "search_iyw_capabilities" => format!("查找“{target}”相关工具"),
            "browser_open" => format!("打开 {target} 网页"),
            _ => kind.label(&target),
        })
        .unwrap_or_else(|| {
            builtin
                .map(|v| v.1)
                .unwrap_or_else(|| fallback(&tool, name, input))
        });
    (kind, label)
}

fn target(kind: Kind, input: &Value) -> Option<String> {
    match kind {
        Kind::Read | Kind::Write | Kind::Edit | Kind::Folder => field(
            input,
            &[
                "file_path",
                "filePath",
                "path",
                "filename",
                "directory",
                "dir_path",
            ],
            0,
        )
        .map(|s| leaf(&s).to_owned()),
        Kind::Search => field(
            input,
            &["query", "pattern", "search_query", "search_term"],
            0,
        )
        .filter(|s| !sensitive(s)),
        Kind::Fetch => field(input, &["url", "uri"], 0)
            .and_then(|s| Url::parse(&s).ok())
            .and_then(|u| u.host_str().map(str::to_owned)),
        Kind::Skill => field(input, &["skill", "name"], 0),
        _ => None,
    }
}

fn fallback(tool: &str, name: &str, input: &Value) -> String {
    if natural(name) {
        return name.into();
    }
    if tool == "read_iyw_capability" || tool == "invoke_iyw_capability" {
        let capability = field(
            input,
            &["tool_name", "toolName", "operation", "capability_id"],
            0,
        );
        if let Some(id) = capability.filter(|s| !sensitive(s)) {
            let words = id
                .split(['.', '_'])
                .filter(|s| !s.is_empty() && *s != "iyw" && *s != "v1")
                .collect::<Vec<_>>()
                .join(" ");
            return if tool == "read_iyw_capability" {
                format!("查看“{words}”的工具用法")
            } else {
                format!("调用 {words}")
            };
        }
    }
    match tool {
        "exec_command" | "bash" | "shell" => "执行命令",
        "read" | "read_file" => "读取文件",
        "write" | "write_file" => "写入文件",
        "edit" | "apply_patch" => "修改文件",
        "ls" | "list_dir" | "list_directory" => "查看目录",
        "grep" | "glob" => "搜索文件",
        "websearch" => "搜索网页",
        "webfetch" => "读取网页",
        "invoke_iyw_capability" => "调用工具",
        "read_iyw_capability" => "查看工具用法",
        "search_iyw_capabilities" => "查找可用工具",
        _ => "调用工具",
    }
    .into()
}

pub fn field(input: &Value, keys: &[&str], depth: usize) -> Option<String> {
    if depth > 4 {
        return None;
    }
    if let Some(s) = input.as_str() {
        return serde_json::from_str::<Value>(s)
            .ok()
            .and_then(|v| field(&v, keys, depth + 1));
    }
    keys.iter()
        .find_map(|k| {
            input[*k]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().to_owned())
        })
        .or_else(|| {
            ["input", "arguments", "params", "payload"]
                .iter()
                .find_map(|k| input.get(*k).and_then(|v| field(v, keys, depth + 1)))
        })
}

fn sensitive(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.contains("bearer ")
        || [
            "token", "password", "secret", "api_key", "api-key", "apikey",
        ]
        .iter()
        .any(|key| {
            lower
                .split(key)
                .skip(1)
                .any(|tail| tail.trim_start().starts_with([':', '=']))
        })
}
fn natural(s: &str) -> bool {
    !s.is_empty()
        && s.chars().count() <= 180
        && !sensitive(s)
        && !command_title(s)
        && !s.to_ascii_lowercase().contains("iyw-claw-builtin")
        && !s.contains(['_', ':', '：'])
        && !s.contains([
            '\n', '\r', '`', '{', '}', '[', ']', '=', '|', ';', '&', '<', '>', '/', '\\',
        ])
        && !matches!(
            s,
            "正在执行命令"
                | "执行命令"
                | "执行工作区操作"
                | "运行命令"
                | "读取文件"
                | "调用工具"
                | "查找可用工具"
                | "查看工具用法"
        )
        && (s.chars().any(|c| ('\u{3400}'..='\u{9fff}').contains(&c))
            || s.split_whitespace().count() >= 2)
}
fn command_title(s: &str) -> bool {
    let first = s
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        first.as_str(),
        "git"
            | "cargo"
            | "curl"
            | "wget"
            | "node"
            | "npm"
            | "pnpm"
            | "yarn"
            | "python"
            | "powershell"
            | "pwsh"
            | "cmd"
            | "bash"
            | "sh"
            | "cat"
            | "ls"
            | "rg"
            | "get-content"
            | "get-childitem"
    )
}
fn leaf(s: &str) -> &str {
    s.trim_matches(['\'', '"'])
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
}

#[path = "command_activity.rs"]
mod command;
use command::command_activity;
