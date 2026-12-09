use crate::{
    attachment::Attachment,
    composer_plugin::Plugin,
    user_message_copy::{prompt_name, FILE_PREFIXES},
};
use gpui_kit::component::input::InputContent;
use std::ops::Range;
#[path = "history_reference_badge.rs"]
mod badge;
#[path="history_reference_link.rs"] mod link;
#[path="history_resources.rs"] pub(crate) mod resources;

#[derive(Clone)]
struct Reference {
    range: Range<usize>,
    kind: &'static str,
    slug: Option<String>,
    target: Option<String>,
    label: String,
}

pub(crate) fn draft_text(content: &InputContent) -> String {
    let mut output = String::new();
    let mut cursor = 0;
    for span in content.tokens() {
        output.push_str(&content.text()[cursor..span.range().start]);
        let token = span.token();
        if let Some(plugin) = Plugin::read(token) {
            output.push_str(&plugin.instruction());
        } else if let Some(file) = Attachment::read(token) {
            if !file.image {
                output.push_str(&file.prompt());
            }
        } else if let Some(skill) = crate::composer_sources::LocalSkill::read(token) {
            output.push('$');
            output.push_str(&skill.id);
        } else if let Some(skill) = crate::scenario_content::Skill::from_token(token) {
            if !skill.hidden {
                output.push('$');
                output.push_str(&skill.slug);
            }
        } else {
            output.push_str(token.text());
        }
        cursor = span.range().end;
    }
    output.push_str(&content.text()[cursor..]);
    output
}

#[path = "history_reference_layout.rs"]
mod layout;
pub(crate) use layout::view;

fn parse(source: &str) -> Vec<Reference> {
    let mut refs = Vec::new();
    let mut cursor = 0;
    while cursor < source.len() {
        if source[cursor..].starts_with('[') {
            if let Some((_, _, used)) = link::span(&source[cursor..]) {
                if let Some(mut reference) = link::read(&source[cursor..]) {
                    reference.range = cursor..cursor + used;
                    refs.push(reference);
                }
                cursor += used;
                continue;
            }
        }
        if source[cursor..].starts_with("\\[") {
            cursor += 2;
            continue;
        }
        if let Some(mut reference) = match_reference(source, cursor) {
            reference.range = cursor..cursor + reference.range.end;
            cursor = reference.range.end;
            refs.push(reference);
        } else {
            cursor += source[cursor..]
                .chars()
                .next()
                .expect("valid UTF-8 boundary")
                .len_utf8();
        }
    }
    refs
}

fn match_reference(source: &str, start: usize) -> Option<Reference> {
    let rest = &source[start..];
    for (idx, prefix) in FILE_PREFIXES.iter().enumerate() {
        if let Some(code) = rest.strip_prefix(prefix) {
            let fence = code.bytes().take_while(|b| *b == b'`').count();
            let (label, used) = prompt_name(code, fence)?;
            return Some(Reference {
                target: Some(label.clone()),
                slug: None,
                range: 0..prefix.len() + used,
                kind: if idx == 0 { "file" } else { "folder" },
                label,
            });
        }
    }
    if rest.starts_with("本次使用插件") {
        return plugin_reference(rest);
    }
    if rest.starts_with('[') {
        return link::read(rest);
    }
    if let Some(file) = bare_file(source, start) { return Some(file); }
    let boundary = start == 0
        || source[..start]
            .chars()
            .next_back()
            .is_some_and(char::is_whitespace);
    let mut bytes = rest.bytes();
    if boundary && matches!(bytes.next()?, b'$' | b'/') && bytes.next()?.is_ascii_alphabetic() {
        let size = rest[1..]
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            .count()
            + 1;
        if rest.as_bytes().get(size) == Some(&b'/') {
            return None;
        }
        return Some(Reference {
            target: None,
            range: 0..size,
            slug: None,
            kind: if matches!(&rest[1..size], "goal" | "loop") { "task" } else { "skill" },
            label: rest[1..size].into(),
        });
    }
    None
}

fn bare_file(source: &str, start: usize) -> Option<Reference> {
    let rest = &source[start..];
    if !rest.starts_with("fusion-file:") || source[..start].chars().next_back()
        .is_some_and(|c| "/#?=&%".contains(c)) { return None; }
    let length = rest.bytes().take_while(|c| c.is_ascii_alphanumeric() || b":.-".contains(c)).count();
    let candidate = rest[..length].trim_end_matches('.');
    let id = crate::fusion_file::id(candidate)?;
    if rest[candidate.len()..].chars().next().is_some_and(|c|
        c.is_ascii_alphanumeric() || "_/%?#=-".contains(c)) { return None; }
    Some(Reference { range: 0..candidate.len(), kind: "file", slug: None, target: None,
        label: format!("attachment.{}", id.rsplit('.').next()?) })
}

fn plugin_reference(source: &str) -> Option<Reference> {
    const END: &str = "请通过当前会话已授权的该插件能力处理以下任务。";
    let line = source.lines().next()?;
    let header = line.strip_prefix("本次使用插件")?.trim_start();
    let (before, after) = header.split_once(END)?;
    let before = before.trim_end().strip_suffix(['，', ','])?.trim_end();
    let before = before.strip_suffix(['）', ')'])?;
    let open = before.rfind(['（', '('])?;
    let label = header[..open].trim();
    let slug = before[open..].strip_prefix(['（', '('])?.trim();
    if label.is_empty()
        || slug.is_empty()
        || slug.contains("..")
        || !slug
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
    {
        return None;
    }
    let mut used = line.len() - after.len();
    if let Some(skills) = after.trim_start().strip_prefix("本次可用技能 ") {
        if let Some((ids, rest)) = skills.split_once('。') {
            if !ids.trim().is_empty()
                && ids.split_whitespace().all(|s| {
                    s.strip_prefix(['$', '/']).is_some_and(|id| {
                        !id.is_empty()
                            && id
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                    })
                })
            {
                used = line.len() - rest.len();
            }
        }
    }
    Some(Reference {
        range: 0..used,
        target: None,
        slug: Some(slug.to_owned()),
        kind: "plugin",
        label: label.into(),
    })
}
