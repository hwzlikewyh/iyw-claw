use std::collections::HashSet;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use uuid::Uuid;
use walkdir::WalkDir;

use crate::parsers::ParseError;

#[derive(Deserialize)]
struct Header {
    id: Uuid,
    history_base: Option<Bookmark>,
    forked_from_id: Option<Uuid>,
    forked_from_ordinal_exclusive: Option<u64>,
    #[serde(default)]
    attached_thread: bool,
}

#[derive(Deserialize)]
struct Bookmark {
    thread_id: Uuid,
    end_byte_offset: u64,
    end_ordinal_exclusive: u64,
}

type Reader = BufReader<Box<dyn Read>>;
type Lines = Box<dyn Iterator<Item = io::Result<String>>>;

fn open(path: &Path) -> io::Result<Reader> {
    let file = File::open(path)?;
    let reader: Box<dyn Read> = if path.extension().is_some_and(|ext| ext == "zst") {
        Box::new(zstd::stream::read::Decoder::new(file)?)
    } else {
        Box::new(file)
    };
    Ok(BufReader::new(reader))
}

impl super::CodexParser {
    /// 只打开当前会话自己的记录，工具图片溯源不沿书签进入其他线程。
    pub(crate) fn open_active_rollout(&self, session: &str) -> Option<impl BufRead> {
        let id = Uuid::parse_str(session).ok()?;
        let path = super::billing_sources::cached_path(&self.base_dir, session).or_else(|| {
            let (path, owner) = ancestor(&self.base_dir, id).ok()?;
            (owner == id).then_some(path)
        })?;
        let relative = path.strip_prefix(&self.base_dir).ok()?;
        let expected = self.base_dir.canonicalize().ok()?.join(relative);
        if path.canonicalize().ok()? != expected || !expected.is_file() {
            return None;
        }
        open(&expected).ok()
    }
}

fn header(path: &Path) -> Result<Option<Header>, ParseError> {
    let mut line = String::new();
    open(path)?.read_line(&mut line)?;
    let Ok(record) = serde_json::from_str::<serde_json::Value>(&line) else {
        return Ok(None);
    };
    if record["type"] != "session_meta" || record["payload"]["history_mode"] != "paginated" {
        return Ok(None);
    }
    Ok(Some(serde_json::from_value(record["payload"].clone())?))
}

fn visible_parent(meta: Header) -> Option<Bookmark> {
    let base = meta.history_base?;
    let fork_end = meta.forked_from_ordinal_exclusive.or_else(|| {
        (meta.forked_from_id == Some(base.thread_id)).then_some(base.end_ordinal_exclusive)
    });
    // 附属线程只显示自己的消息；普通编辑分支显示原生书签前的消息。
    if meta.attached_thread && fork_end.is_some_and(|end| base.end_ordinal_exclusive <= end) {
        return None;
    }
    Some(base)
}

fn ancestor(sessions: &Path, id: Uuid) -> Result<(PathBuf, Uuid), ParseError> {
    let archived = sessions.with_file_name("archived_sessions");
    let id_text = id.to_string();
    for entry in [sessions, &archived]
        .into_iter()
        .flat_map(|dir| WalkDir::new(dir).into_iter().filter_map(Result::ok))
    {
        let Some(name) = entry.file_name().to_str() else {
            continue;
        };
        let plain = name.strip_suffix(".zst").unwrap_or(name);
        let Some(stem) = plain
            .strip_prefix("rollout-")
            .and_then(|s| s.strip_suffix(".jsonl"))
        else {
            continue;
        };
        let Some(prefix) = stem.strip_suffix(&id_text) else {
            continue;
        };
        if !entry.file_type().is_file() {
            continue;
        }
        if prefix.ends_with('-') {
            return Ok((entry.into_path(), id));
        }
        // 回退后文件名为 timestamp-owner_rollout，书签引用不可变的 rollout ID。
        let owner = prefix
            .strip_suffix('_')
            .and_then(|name| name.get(name.len().checked_sub(id_text.len())?..));
        if let Some(owner) = owner.and_then(|id| Uuid::parse_str(id).ok()) {
            return Ok((entry.into_path(), owner));
        }
    }
    Err(ParseError::InvalidData(format!(
        "找不到引用的星河历史段 {id}"
    )))
}

fn prefix(path: &Path, base: &Bookmark) -> Result<Lines, ParseError> {
    // 书签是解压后的字节边界。原文件不完整时返回错误，防止残缺历史进入缓存。
    let mut remaining = base.end_byte_offset;
    let expected_end = base.end_ordinal_exclusive;
    let mut reader = open(path)?.take(remaining);
    Ok(Box::new(std::iter::from_fn(move || {
        if remaining == 0 {
            return None;
        }
        let mut line = String::new();
        let result = reader.read_line(&mut line).and_then(|bytes| {
            if bytes == 0 || !line.ends_with('\n') {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "星河历史段未到达记录边界",
                ));
            }
            remaining -= bytes as u64;
            if remaining == 0 {
                let record: serde_json::Value = serde_json::from_str(&line)?;
                if record["ordinal"].as_u64().and_then(|n| n.checked_add(1)) != Some(expected_end) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "星河历史段序号与书签不匹配",
                    ));
                }
            }
            Ok(line)
        });
        if result.is_err() {
            remaining = 0;
        }
        Some(result)
    })))
}

pub(super) fn read(
    sessions: &Path,
    leaf_path: &Path,
) -> Result<impl Iterator<Item = io::Result<String>>, ParseError> {
    let leaf_lines: Lines = Box::new(open(leaf_path)?.lines().filter_map(Result::ok).map(Ok));
    let mut segments = vec![leaf_lines];
    let mut next = header(leaf_path)?.and_then(visible_parent);
    let mut seen = HashSet::new();
    while let Some(base) = next {
        if !seen.insert(base.thread_id) {
            return Err(ParseError::InvalidData("星河历史段存在循环引用".into()));
        }
        let (path, owner) = ancestor(sessions, base.thread_id)?;
        let meta = header(&path)?.filter(|h| h.id == owner).ok_or_else(|| {
            ParseError::InvalidData(format!("星河历史段身份不匹配 {}", base.thread_id))
        })?;
        segments.push(prefix(&path, &base)?);
        next = visible_parent(meta);
    }
    Ok(segments.into_iter().rev().flatten())
}
