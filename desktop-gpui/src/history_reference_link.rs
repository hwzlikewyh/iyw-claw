use super::Reference;

pub(super) fn span(source: &str) -> Option<(String, &str, usize)> {
    let (label, end_label) = label(source)?;
    if label.is_empty() {
        return None;
    }
    let destination = source[end_label..].strip_prefix("](")?;
    let mut chars = destination.char_indices();
    let angled = destination.starts_with('<');
    if angled {
        chars.next();
    }
    while let Some((end, ch)) = chars.next() {
        if ch == '\\'
            && chars
                .clone()
                .next()
                .is_some_and(|(_, c)| !c.is_whitespace())
        {
            chars.next();
            continue;
        }
        if (angled && ch == '>') || (!angled && ch == ')') {
            if angled && !destination[end + 1..].starts_with(')') {
                return None;
            }
            let uri = if angled {
                &destination[1..end]
            } else {
                &destination[..end]
            };
            return Some((label, uri, end_label + 2 + end + if angled { 2 } else { 1 }));
        }
        if matches!(ch, '\n' | '\r' | '<')
            || (!angled && (matches!(ch, '(' | '>') || ch.is_whitespace()))
        {
            return None;
        }
    }
    None
}

pub(super) fn read(source: &str) -> Option<Reference> {
    let (label, uri, end) = span(source)?;
    let (kind, label, slug) = reference(uri, label)?;
    Some(Reference {
        range: 0..end,
        target: (uri.to_ascii_lowercase().starts_with("file:") || uri.starts_with("iyw-claw://workspace-file/")).then(|| uri.to_owned()),
        kind,
        label,
        slug,
    })
}

fn reference(uri: &str, label: String) -> Option<(&'static str, String, Option<String>)> {
    let lower = uri.to_ascii_lowercase();
    if let Some(id) = crate::fusion_file::id(uri) {
        let label = if label.trim().is_empty() || label == uri || label == id {
            format!("attachment.{}", id.rsplit('.').next()?)
        } else {
            label.trim().to_owned()
        };
        return Some(("file", label, None));
    }
    if lower.starts_with("file:") {
        let parsed = url::Url::parse(uri).ok();
        let kind = if parsed.as_ref().is_some_and(|p| p.path().ends_with('/')) {
            "folder"
        } else {
            "file"
        };
        return Some((kind, label, None));
    }
    if !lower.starts_with("iyw-claw://") {
        return None;
    }
    let (kind, id) = uri.get("iyw-claw://".len()..)?.split_once('/')?;
    if id.is_empty() {
        return None;
    }
    match kind.to_ascii_lowercase().as_str() {
        "workspace-file" => Some(("file", label, None)),
        "agent" if valid_agent(id) => Some((
            "agent",
            label.strip_prefix('@').unwrap_or(&label).to_owned(),
            Some(id.to_owned()),
        )),
        "session" => Some(("session", label, None)),
        "commit"
            if id
                .rsplit_once('@')
                .is_some_and(|(_, hash)| !hash.is_empty()) =>
        {
            Some(("commit", label, None))
        }
        "skill" => {
            let id = decode(id).unwrap_or_else(|| id.to_owned());
            let name = label.strip_prefix(['$', '/']).unwrap_or(&label);
            let kind = if matches!(id.as_str(), "goal" | "loop") {
                "task"
            } else {
                "skill"
            };
            Some((
                kind,
                if name.is_empty() { id } else { name.to_owned() },
                None,
            ))
        }
        "embedded" => Some(("file", label, None)),
        "element" if valid_element(uri) => Some(("element", label, None)),
        _ => None,
    }
}

fn valid_agent(id: &str) -> bool {
    let known = [
        "claude_code",
        "codex",
        "open_code",
        "gemini",
        "open_claw",
        "cline",
        "hermes",
        "code_buddy",
        "kimi_code",
        "pi",
        "grok",
        "cursor",
        "deepseek",
    ];
    if known.contains(&id) {
        return true;
    }
    let Some(id) = id.strip_prefix("custom:") else {
        return false;
    };
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('.')
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
        && !known.contains(&id)
        && ![
            "claude-acp",
            "codex-acp",
            "opencode",
            "openclaw-acp",
            "codebuddy-code",
            "kimi-code",
            "pi-acp",
            "grok-build",
            "deepseek-acp",
        ]
        .contains(&id)
}

fn valid_element(uri: &str) -> bool {
    let Ok(url) = url::Url::parse(uri) else {
        return false;
    };
    let Some(tag) = decode(url.path().trim_start_matches('/')) else {
        return false;
    };
    let tag = tag.to_ascii_lowercase();
    tag.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && tag
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && url
            .query_pairs()
            .any(|(key, value)| key == "selector" && !value.trim().is_empty())
}

fn decode(source: &str) -> Option<String> {
    let mut output = Vec::new();
    let mut bytes = source.bytes();
    while let Some(c) = bytes.next() {
        if c == b'%' {
            let (a, b) = (
                char::from(bytes.next()?).to_digit(16)?,
                char::from(bytes.next()?).to_digit(16)?,
            );
            output.push((a * 16 + b) as u8);
        } else {
            output.push(c);
        }
    }
    String::from_utf8(output).ok()
}

fn label(source: &str) -> Option<(String, usize)> {
    let mut label = String::new();
    let mut chars = source.strip_prefix('[')?.char_indices();
    while let Some((index, ch)) = chars.next() {
        match ch {
            '\n' | '\r' | '[' => return None,
            ']' => return Some((label, index + 1)),
            '\\' => {
                let (_, escaped) = chars.next()?;
                if !matches!(
                    escaped,
                    '\\' | '[' | ']' | '(' | ')' | '_' | '*' | '~' | '<' | '>' | '\u{60}'
                ) {
                    label.push('\\');
                }
                label.push(escaped);
            }
            _ => label.push(ch),
        }
    }
    None
}
