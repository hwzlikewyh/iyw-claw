use markdown::{mdast::Node, to_mdast, ParseOptions};
use std::ops::Range;

const MAX_BYTES: usize = 128 * 1024;
const MAX_MARKERS: usize = 2000;
pub(crate) const FILE_PREFIXES: [&str; 2] = [
    "Local file path (use filesystem tools, not MCP resources): ",
    "Local directory path (use filesystem tools, not MCP resources): ",
];

// 对齐 composer-copy-text：保留代码和非本地链接，只还原普通文字的发送转义。
pub(crate) fn display_text(source: &str) -> String {
    let source = local_prompts(source);
    if expensive(&source) {
        return local_links(&source);
    }
    let Ok(root) = to_mdast(&source, &ParseOptions::default()) else {
        return local_links(&source);
    };
    let mut ranges = Vec::new();
    verbatim(&root, &mut ranges);
    let mut output = String::new();
    let mut cursor = 0;
    for (range, replacement) in ranges {
        if range.start < cursor {
            continue;
        }
        output.push_str(&prose(&source[cursor..range.start]));
        output.push_str(replacement.as_deref().unwrap_or(&source[range.clone()]));
        cursor = range.end;
    }
    output.push_str(&prose(&source[cursor..]));
    output
}

fn expensive(source: &str) -> bool {
    source.len() > MAX_BYTES
        || source.lines().take(MAX_MARKERS + 1).count() > MAX_MARKERS
        || source
            .chars()
            .filter(|c| "`*[]<>".contains(*c))
            .take(MAX_MARKERS + 1)
            .count()
            > MAX_MARKERS
}

fn verbatim(node: &Node, output: &mut Vec<(Range<usize>, Option<String>)>) {
    if matches!(node, Node::Code(_) | Node::InlineCode(_) | Node::Link(_)) {
        if let Some(position) = node.position() {
            let name = match node {
                Node::Link(link) if link.url.to_ascii_lowercase().starts_with("file://") => {
                    Some(local_name(
                        &link
                            .children
                            .iter()
                            .map(Node::to_string)
                            .collect::<String>(),
                        &link.url,
                    ))
                }
                _ => None,
            };
            output.push((position.start.offset..position.end.offset, name));
        }
    } else if let Some(children) = node.children() {
        for child in children {
            verbatim(child, output);
        }
    }
}

fn prose(value: &str) -> String {
    let decoded = value
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    let mut chars = decoded.chars().peekable();
    let mut result = String::new();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek().is_some_and(|next| "\\`*_[]~".contains(*next)) {
            result.push(chars.next().unwrap());
        } else {
            result.push(ch);
        }
    }
    result
}

fn basename(value: &str) -> Option<String> {
    let value = value.split(['?', '#']).next().unwrap_or("");
    let name = value.rsplit(['/', '\\']).find(|s| !s.is_empty())?.trim();
    (!name.is_empty() && !name.contains(':')).then(|| name.replace(['\r', '\n'], " "))
}

fn local_name(label: &str, uri: &str) -> String {
    basename(label)
        .or_else(|| {
            url::Url::parse(uri)
                .ok()?
                .to_file_path()
                .ok()
                .and_then(|p| basename(&p.to_string_lossy()))
        })
        .unwrap_or_else(|| "file".into())
}

fn local_prompts(source: &str) -> String {
    let mut output = source.to_owned();
    for prefix in FILE_PREFIXES {
        output = replace_prompt(&output, prefix);
    }
    output
}

fn replace_prompt(source: &str, prefix: &str) -> String {
    let mut result = String::new();
    let mut cursor = 0;
    while let Some(offset) = source[cursor..].find(prefix) {
        let start = cursor + offset;
        let after = start + prefix.len();
        result.push_str(&source[cursor..start]);
        let fence_len = source[after..].chars().take_while(|c| *c == '`').count();
        let replacement = prompt_name(&source[after..], fence_len);
        if let Some((name, end)) = replacement {
            result.push_str(&name);
            cursor = after + end;
        } else {
            result.push_str(prefix);
            cursor = after;
        }
    }
    result.push_str(&source[cursor..]);
    result
}

pub(crate) fn prompt_name(source: &str, fence_len: usize) -> Option<(String, usize)> {
    if fence_len == 0 {
        return None;
    }
    let fence = &source[..fence_len];
    let end = source[fence_len..].find(fence)? + fence_len;
    let path = source[fence_len..end].trim();
    let absolute = path.starts_with('/')
        || path.starts_with("\\\\")
        || (path.as_bytes().get(1) == Some(&b':')
            && path.as_bytes().get(2).is_some_and(|c| b"/\\".contains(c)));
    if !absolute {
        return None;
    }
    let mut label = path.rsplit(['/', '\\']).find(|s| !s.is_empty())?.to_owned();
    if let Some((name, range)) = label.split_once("#L") {
        if range.chars().all(|c| c.is_ascii_digit() || c == '-') {
            label = format!("{name}:{range}");
        }
    }
    Some((label, end + fence_len))
}

// 超长消息只扫描本地链接，避免同步 Markdown 解析阻塞界面。
fn local_links(source: &str) -> String {
    let mut output = String::new();
    let mut cursor = 0;
    while let Some(offset) = source[cursor..].find("](") {
        let end_label = cursor + offset;
        let Some(end) = source[end_label + 2..].find(')') else {
            break;
        };
        let end = end_label + 2 + end;
        let uri = source[end_label + 2..end].trim().trim_matches(['<', '>']);
        let start = source[cursor..end_label].rfind('[').map(|p| cursor + p);
        if let Some(start) = start.filter(|_| uri.to_ascii_lowercase().starts_with("file://")) {
            output.push_str(&source[cursor..start]);
            output.push_str(&local_name(&prose(&source[start + 1..end_label]), uri));
        } else {
            output.push_str(&source[cursor..=end]);
        }
        cursor = end + 1;
    }
    output.push_str(&source[cursor..]);
    output
}
