use chrono::Utc;
use std::io::{BufRead, BufReader};

use crate::models::{AgentType, ContentBlock, MessageTurn, TurnRole};

use super::{
    session_state::{LiveContentBlock, SessionState},
    transcript,
};

pub(crate) struct Capture {
    header: transcript::TranscriptHeader,
    turn: MessageTurn,
}

impl Capture {
    pub(crate) fn from_state(state: &SessionState) -> Option<Self> {
        if state.agent_type != AgentType::ClaudeCode || !state.turn_in_flight {
            return None;
        }
        let live = state.live_message.as_ref()?;
        let blocks: Vec<_> = live
            .content
            .iter()
            .filter_map(|block| match block {
                LiveContentBlock::Thinking { text } => {
                    Some(ContentBlock::Thinking { text: text.clone() })
                }
                _ => None,
            })
            .collect();
        if !blocks.iter().any(
            |block| matches!(block, ContentBlock::Thinking { text } if !text.trim().is_empty()),
        ) {
            return None;
        }
        let session = state.external_id.as_deref()?;
        let cwd = state
            .working_dir
            .as_ref()
            .map(|path| path.to_string_lossy())
            .unwrap_or_default();
        Some(Self {
            header: transcript::TranscriptHeader::new(state.agent_type, session, &cwd),
            turn: MessageTurn {
                id: live.id.clone(),
                fork_message_id: None,
                role: TurnRole::Assistant,
                blocks,
                timestamp: live.started_at,
                completed_at: Some(Utc::now()),
                usage: None,
                duration_ms: None,
                model: state.current_model.clone(),
            },
        })
    }

    /// 完成事件发出前只保存一次，沿已有会话记录格式，不逐 token 写盘。
    pub(crate) async fn persist(self) {
        let result = tokio::task::spawn_blocking(move || {
            transcript::write_header(self.header.agent, &self.header)?;
            transcript::append_turn(self.header.agent, &self.header.session_id, self.turn)
        })
        .await;
        match result {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                tracing::error!(%error, "[reasoning-history] cannot save displayed reasoning")
            }
            Err(error) => tracing::error!(%error, "[reasoning-history] save task failed"),
        }
    }
}

/// 原生记录为权威；只补本机实际展示过但原生记录留空的思考。
pub(crate) fn enrich(session: &str, turns: &mut [MessageTurn]) {
    let Some(path) = transcript::transcript_path_in(
        &crate::paths::iyw_claw_acp_transcripts_root(),
        crate::acp::registry::registry_id_for(AgentType::ClaudeCode),
        session,
    ) else {
        return;
    };
    let Ok(file) = std::fs::File::open(path) else {
        return;
    };
    let mut valid = false;
    // 每次只解码一个回合，避免为补充当前历史页读入整份思考记录。
    for line in BufReader::new(file).lines() {
        let Ok(line) = line else { break };
        match serde_json::from_str::<transcript::TranscriptRecord>(&line) {
            Ok(transcript::TranscriptRecord::Header { header }) => {
                valid = header.agent == AgentType::ClaudeCode
                    && header.session_id == session
                    && header.version == transcript::TRANSCRIPT_SCHEMA_VERSION;
            }
            Ok(transcript::TranscriptRecord::Turn { version, turn, .. })
                if valid && version == transcript::TRANSCRIPT_SCHEMA_VERSION =>
            {
                fill(turns, &turn)
            }
            _ => {}
        }
    }
}

fn fill(turns: &mut [MessageTurn], saved: &MessageTurn) {
    let texts: Vec<_> = saved.blocks.iter().filter_map(thinking).collect();
    if !texts.iter().any(|text| !text.trim().is_empty()) {
        return;
    }
    let Some(end) = saved.completed_at else {
        return;
    };
    let rows: Vec<_> = turns
        .iter()
        .enumerate()
        .filter_map(|(index, turn)| {
            (matches!(turn.role, TurnRole::Assistant)
                && turn.timestamp >= saved.timestamp
                && turn.timestamp <= end)
                .then_some(index)
        })
        .collect();
    let Some(&first) = rows.first() else { return };
    let slots: Vec<_> = rows
        .iter()
        .flat_map(|&row| {
            turns[row]
                .blocks
                .iter()
                .enumerate()
                .filter_map(move |(block, value)| thinking(value).map(|_| (row, block)))
        })
        .collect();
    if slots.len() == texts.len() {
        for ((row, block), text) in slots.into_iter().zip(texts) {
            if let ContentBlock::Thinking { text: current } = &mut turns[row].blocks[block] {
                if current.trim().is_empty() {
                    *current = text.to_owned();
                }
            }
        }
    } else if slots.is_empty() && rows.len() == 1 {
        let blocks = texts
            .into_iter()
            .filter(|text| !text.trim().is_empty())
            .map(|text| ContentBlock::Thinking {
                text: text.to_owned(),
            });
        turns[first].blocks.splice(0..0, blocks);
    }
}

pub(crate) async fn enrich_cached(
    mut detail: crate::models::DbConversationDetail,
) -> Result<crate::models::DbConversationDetail, crate::app_error::AppCommandError> {
    if detail.summary.agent_type != AgentType::ClaudeCode {
        return Ok(detail);
    }
    let Some(session) = detail.summary.external_id.clone() else {
        return Ok(detail);
    };
    tokio::task::spawn_blocking(move || {
        enrich(&session, &mut detail.turns);
        detail
    })
    .await
    .map_err(|error| {
        crate::app_error::AppCommandError::task_execution_failed("读取已保存的思考失败")
            .with_detail(error.to_string())
    })
}

fn thinking(block: &ContentBlock) -> Option<&str> {
    match block {
        ContentBlock::Thinking { text } => Some(text),
        _ => None,
    }
}
