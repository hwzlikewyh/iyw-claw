//! 远山的实时通知可能晚于历史落盘。仅对缺少回执的消息补读网关请求编号。
use super::{Actor, LedgerSource};
use crate::acp::runtime_task_receipts::{from_sdk, TaskReceipt};
use crate::models::{DbConversationDetail, TurnRole};
use crate::parsers::claude;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader};

pub(super) async fn recover(
    detail: &DbConversationDetail,
    actors: Vec<Actor>,
    source: &mut LedgerSource,
) {
    let missing: HashSet<_> = detail
        .turns
        .iter()
        .filter(|turn| matches!(turn.role, TurnRole::Assistant) && turn.usage.is_some())
        .filter_map(|turn| turn.fork_message_id.as_ref())
        .filter(|id| !source.messages.contains_key(*id) && !source.ambiguous_messages.contains(*id))
        .cloned()
        .collect();
    if missing.is_empty() {
        return;
    }
    let expected = missing.len();
    let recovered = tokio::task::spawn_blocking(move || read(actors, &missing)).await;
    let recovered = match recovered {
        Ok(rows) => rows,
        Err(error) => {
            source.incomplete = true;
            tracing::warn!(%error, "[conversation-points] history receipt reader failed");
            return;
        }
    };
    let added = append_unique(source, recovered);
    source.incomplete |= added < expected;
    tracing::debug!(
        expected,
        added,
        "[conversation-points] matched missing history receipts"
    );
}

fn append_unique(source: &mut LedgerSource, rows: Vec<(Actor, TaskReceipt)>) -> usize {
    let mut by_request = HashMap::new();
    for (actor, row) in rows {
        by_request
            .entry(row.request_id.clone())
            .and_modify(|entry| *entry = None)
            .or_insert(Some((actor, row)));
    }
    for row in &source.requests {
        by_request.remove(&row.request_id);
    }
    let before = source.requests.len();
    for (actor, receipt) in by_request.into_values().flatten() {
        source.append(&actor, receipt);
    }
    source.requests.len() - before
}

fn read(actors: Vec<Actor>, missing: &HashSet<String>) -> Vec<(Actor, TaskReceipt)> {
    let mut matches: HashMap<String, Option<(Actor, TaskReceipt)>> = HashMap::new();
    for actor in actors.into_iter().filter(|actor| actor.own) {
        let Some(path) = claude::find_session_file(&actor.id) else {
            continue;
        };
        if let Err(error) = read_session((&actor, &path), missing, &mut matches) {
            tracing::warn!(%error, "[conversation-points] failed to read history receipts");
        }
    }
    matches.into_values().flatten().collect()
}

fn read_session(
    (actor, path): (&Actor, &std::path::Path),
    missing: &HashSet<String>,
    matches: &mut HashMap<String, Option<(Actor, TaskReceipt)>>,
) -> std::io::Result<()> {
    let file = std::fs::File::open(path)?;
    for line in BufReader::new(file).lines() {
        let Some(row) = receipt(&actor.id, &line?, missing) else {
            continue;
        };
        // 同一消息的多个片段必须指向唯一请求。冲突时留待核对，不按时间猜测。
        let key = row.turn_id.clone();
        let entry = matches
            .entry(key)
            .or_insert_with(|| Some((actor.clone(), row.clone())));
        if entry.as_ref().is_some_and(|(_, other)| {
            other.request_id != row.request_id || other.thread_id != row.thread_id
        }) {
            *entry = None;
        }
    }
    Ok(())
}

fn receipt(session: &str, line: &str, missing: &HashSet<String>) -> Option<TaskReceipt> {
    if !line.contains("\"assistant\"")
        || (!line.contains("\"requestId\"") && !line.contains("\"request_id\""))
    {
        return None;
    }
    let event: serde_json::Value = serde_json::from_str(line).ok()?;
    if event.get("sessionId")?.as_str()? != session
        || event["isSidechain"] == true
        || !event["parentToolUseId"].is_null()
        || claude::is_meta_message(&event)
        || claude::is_synthetic_assistant(&event)
    {
        return None;
    }
    let row = from_sdk(session, &event)?;
    (row.parent_tool_use_id.is_none()
        && (missing.contains(&row.turn_id) || missing.contains(&row.message_id)))
    .then_some(row)
}
