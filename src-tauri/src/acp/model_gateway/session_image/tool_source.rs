//! 压缩后的图片可能只剩资源 ID，沿本会话的工具回执找回对应的原图。
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, Read};
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::{limits, managed_reference};
use crate::commands::{chat_attachments::user_facing_path, chat_image::read_image_file};
use crate::parsers::codex::CodexParser;

pub(super) fn read(
    chat: &Path,
    session: &str,
    (id, digest): (&str, &str),
) -> Result<Vec<u8>, &'static str> {
    let parser = CodexParser::new();
    let history = parser
        .open_active_rollout(session)
        .ok_or("history_unavailable")?;
    let mut reader = history.take(limits::MAX_BODY_BYTES);
    let mut line = Vec::new();
    if !next_line(&mut reader, &mut line)? || !matches_session(&line, session, chat) {
        return Err("history_scope_mismatch");
    }
    let mut pending = HashMap::new();
    let mut remaining = limits::MAX_BODY_BYTES;
    let mut candidates = 0;
    while next_line(&mut reader, &mut line)? {
        let Some(source) = matching_source(&line, &mut pending, id) else {
            continue;
        };
        candidates += 1;
        if candidates > limits::MAX_IMAGES {
            return Err("tool_image_scan_limit");
        }
        let Some((file, size)) = open_local_image(chat, &source) else {
            continue;
        };
        remaining = remaining.checked_sub(size).ok_or("tool_image_scan_limit")?;
        if let Some(bytes) = read_image_file(file, Some(digest)) {
            return Ok(bytes);
        }
    }
    if reader.limit() == 0 {
        return Err("history_scan_limit");
    }
    Err(if candidates == 0 {
        "no_matching_view_image"
    } else {
        "tool_image_unverified"
    })
}

// 历史里可能含有大段内联数据。超长行跳到下一条边界，禁止将截断片段当成回执。
fn next_line(reader: &mut impl BufRead, line: &mut Vec<u8>) -> Result<bool, &'static str> {
    line.clear();
    let mut record = reader.by_ref().take(limits::MEMORY_BODY_BYTES as u64);
    let bytes = record
        .read_until(b'\n', line)
        .map_err(|_| "history_read_failed")?;
    if bytes == 0 {
        return Ok(false);
    }
    if !line.ends_with(b"\n") {
        reader
            .skip_until(b'\n')
            .map_err(|_| "history_read_failed")?;
        line.clear();
    }
    Ok(true)
}

fn matches_session(line: &[u8], session: &str, chat: &Path) -> bool {
    let Ok(meta) = serde_json::from_slice::<Value>(line) else {
        return false;
    };
    let Some(cwd) = meta["payload"]["cwd"].as_str() else {
        return false;
    };
    meta["type"] == "session_meta"
        && meta["payload"]["id"] == session
        && Path::new(&user_facing_path(Path::new(cwd))) == Path::new(&user_facing_path(chat))
}

fn matching_source(
    line: &[u8],
    pending: &mut HashMap<String, PathBuf>,
    id: &str,
) -> Option<PathBuf> {
    let line = std::str::from_utf8(line).ok()?;
    if !line.contains(r#""view_image""#)
        && (pending.is_empty() || !line.contains(r#""function_call"#))
    {
        return None;
    }
    let record: Value = serde_json::from_str(line).ok()?;
    if record["type"] != "response_item" {
        return None;
    }
    let item = &record["payload"];
    let call = item["call_id"].as_str().filter(|call| !call.is_empty())?;
    match item["type"].as_str()? {
        "function_call" => {
            pending.remove(call);
            if pending.len() < limits::MAX_IMAGES {
                let path = view_image_path(item)?;
                pending.insert(call.to_owned(), path);
            }
            None
        }
        "function_call_output" => {
            let source = pending.remove(call)?;
            let parts = item["output"].as_array()?;
            parts
                .iter()
                .any(|part| managed_reference(part) == Some(id))
                .then_some(source)
        }
        _ => None,
    }
}

fn view_image_path(item: &Value) -> Option<PathBuf> {
    if item["name"] != "view_image" || (!item["status"].is_null() && item["status"] != "completed")
    {
        return None;
    }
    let parsed;
    let args = match &item["arguments"] {
        Value::String(raw) => {
            parsed = serde_json::from_str::<Value>(raw).ok()?;
            &parsed
        }
        args => args,
    };
    let path = args["path"].as_str()?;
    if !args["environment_id"].is_null()
        || path.starts_with("iyw-image-v1-")
        || path.contains("://")
    {
        return None;
    }
    Some(PathBuf::from(path))
}

fn open_local_image(chat: &Path, source: &Path) -> Option<(File, u64)> {
    let source = PathBuf::from(user_facing_path(source));
    let relative = if source.is_absolute() {
        source.strip_prefix(user_facing_path(chat)).ok()?
    } else {
        &source
    };
    let mut path = chat.to_owned();
    for component in relative.components() {
        let name = match component {
            Component::CurDir => continue,
            Component::Normal(name) => name,
            _ => return None,
        };
        if name.to_str()?.contains(':') {
            return None;
        }
        path.push(name);
        if path.symlink_metadata().ok()?.is_symlink() {
            return None;
        }
    }
    if !path.is_file() || path.canonicalize().ok()? != path {
        return None;
    }
    let file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    (size <= limits::MAX_IMAGE_BYTES).then_some((file, size))
}
