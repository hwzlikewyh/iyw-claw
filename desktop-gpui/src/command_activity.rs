use super::*;

const SHELL_DEPTH: usize = 3;
const VALUE_OPTIONS: &[&str] = &[
    "-totalcount",
    "-tail",
    "-encoding",
    "-filter",
    "-include",
    "-exclude",
    "-g",
    "--glob",
    "-t",
    "--type",
    "--type-not",
    "-m",
    "--max-count",
];
const DISPLAY_SUBCOMMANDS: &[&str] = &[
    "build", "check", "test", "lint", "status", "diff", "install", "run", "dev", "exec",
];

pub(super) fn command_activity(input: &Value) -> Option<(Kind, String)> {
    let raw = command_text(input)?;
    for command in raw
        .split([';', '\r', '\n'])
        .flat_map(|s| s.split("&&"))
        .flat_map(|s| s.split("||"))
    {
        let tokens = tokens(command, false);
        let Some(first) = tokens.first() else {
            continue;
        };
        if let Some(operation) = read_operation(&tokens, input) {
            return Some(operation);
        }
        if !matches!(
            unquote(first).to_ascii_lowercase().as_str(),
            "pwd" | "get-location" | "cd" | "set-location"
        ) {
            break;
        }
    }
    let words = tokens(&raw, true);
    let first = safe_target(words.first().copied(), true)?;
    if !first
        .chars()
        .all(|c| c.is_alphanumeric() || "_.-".contains(c))
    {
        return None;
    }
    let target = words
        .get(1)
        .filter(|s| DISPLAY_SUBCOMMANDS.contains(s))
        .map_or_else(|| first.clone(), |sub| format!("{first} {sub}"));
    Some((Kind::Command, target))
}

fn command_text(input: &Value) -> Option<String> {
    let mut text = field(input, &["cmd", "command", "script"], 0)
        .or_else(|| {
            ["cmd", "command", "script"].iter().find_map(|key| {
                input[*key].as_array().map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(" ")
                })
            })
        })
        .or_else(|| {
            input
                .as_str()
                .filter(|s| !s.trim_start().starts_with(['{', '[']))
                .map(str::to_owned)
        })?;
    for _ in 0..SHELL_DEPTH {
        let words = tokens(&text, false);
        let first = words.get(usize::from(words.first() == Some(&"&")))?;
        let executable = leaf(unquote(first)).to_ascii_lowercase();
        if !matches!(
            executable.trim_end_matches(".exe"),
            "powershell" | "pwsh" | "sh" | "bash" | "zsh" | "cmd"
        ) {
            break;
        }
        let flag = words.iter().position(|s| shell_flag(s));
        let Some(flag) = flag.filter(|i| i + 1 < words.len()) else {
            break;
        };
        text = unquote(&words[flag + 1..].join(" ")).to_owned();
    }
    (!text.is_empty()).then_some(text)
}

fn shell_flag(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    matches!(value.as_str(), "-command" | "-commandwithargs" | "/c")
        || value
            .strip_prefix('-')
            .and_then(|s| s.strip_suffix('c'))
            .is_some_and(|s| s.bytes().all(|c| c.is_ascii_lowercase()))
}

// 与原前端的词法规则一致：仅切分展示文字，不执行 shell 或展开变量。
fn tokens(mut text: &str, command_only: bool) -> Vec<&str> {
    let mut result = Vec::new();
    while !text.is_empty() {
        text = text.trim_start_matches(|c: char| {
            c.is_whitespace() || c == '|' || (command_only && c == ';')
        });
        if text.is_empty() {
            break;
        }
        let first = text.chars().next().unwrap();
        let quoted = matches!(first, '\'' | '"')
            .then(|| {
                text[1..]
                    .find(['\r', '\n', first])
                    .filter(|end| text.as_bytes()[end + 1] == first as u8)
                    .map(|end| end + 2)
            })
            .flatten();
        let end = quoted.unwrap_or_else(|| {
            text.find(|c: char| c.is_whitespace() || c == '|' || (command_only && c == ';'))
                .unwrap_or(text.len())
        });
        result.push(&text[..end]);
        text = &text[end..];
    }
    result
}

fn unquote(value: &str) -> &str {
    if value.len() >= 2
        && matches!(value.as_bytes()[0], b'\'' | b'"')
        && value.as_bytes().first() == value.as_bytes().last()
    {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

fn target_argument<'a>(args: &[&'a str]) -> Option<&'a str> {
    if let Some(index) = args.iter().position(|s| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "-literalpath" | "-path" | "-pattern" | "-e" | "-regexp"
        )
    }) {
        return args.get(index + 1).copied();
    }
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if VALUE_OPTIONS.contains(&arg.to_ascii_lowercase().as_str()) {
            args.next();
        } else if !arg.starts_with('-') {
            return Some(arg);
        }
    }
    None
}

fn safe_target(value: Option<&str>, file: bool) -> Option<String> {
    let text = unquote(value?).trim_end_matches(['/', '\\']);
    if text.is_empty()
        || text.contains(['\r', '\n', '$', '`', '{', '}', '|', ';', '&', '<', '>'])
        || sensitive(text)
    {
        return None;
    }
    Some(if file { leaf(text) } else { text }.to_owned())
}

fn read_operation(tokens: &[&str], input: &Value) -> Option<(Kind, String)> {
    let executable = unquote(tokens.first()?).to_ascii_lowercase();
    let target = target_argument(&tokens[1..]);
    match executable.as_str() {
        "get-content" | "gc" | "cat" | "type" => safe_target(target, true).map(|s| (Kind::Read, s)),
        "get-childitem" | "gci" | "ls" | "dir" => {
            let directory = field(input, &["workdir", "cwd"], 0);
            safe_target(target.or(directory.as_deref()), true).map(|s| (Kind::Folder, s))
        }
        "rg" | "grep" | "select-string" if !tokens.contains(&"--files") => {
            safe_target(target, false).map(|s| (Kind::Search, s))
        }
        _ => None,
    }
}
