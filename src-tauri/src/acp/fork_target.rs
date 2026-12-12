use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::acp::error::AcpError;
use crate::models::{AgentType, ContentBlock, TurnRole};

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForkTarget {
    pub session_id: String,
    pub message_id: String,
    #[serde(default)]
    pub edit: Option<EditMessage>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditMessage {
    pub turn_id: String,
    pub original_text: String,
    pub text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForkSessionOptions {
    pub connection_id: String,
    pub conversation_id: Option<i32>,
    pub folder_id: Option<i32>,
    pub target: Option<ForkTarget>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForkPoint {
    pub version: u8,
    pub message_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_first_turn: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edit_boundary: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_user_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_fingerprint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_occurrence: Option<usize>,
    #[serde(skip)]
    message_text: Option<String>,
}

impl ForkPoint {
    pub(crate) fn metadata(&self, native_history_fork: bool) -> serde_json::Value {
        let mut value = serde_json::json!(self);
        if native_history_fork {
            if let Some(text) = &self.message_text {
                value["messageText"] = serde_json::json!(text);
            }
        }
        value
    }
}

pub fn supports_history(agent: AgentType) -> bool {
    matches!(
        agent,
        AgentType::ClaudeCode | AgentType::Codex | AgentType::OpenCode
    )
}

pub fn validate_runtime(
    agent: AgentType,
    version: Option<&str>,
    native_history_fork: bool,
) -> Result<(), AcpError> {
    if agent == AgentType::Codex && native_history_fork {
        return Ok(());
    }
    if crate::internal_xinghe_worker::is_desktop_agent(agent) {
        return Err(AcpError::protocol(
            "当前内置星河尚不支持历史消息分叉，请更新应用",
        ));
    }
    let minimum = match agent {
        AgentType::ClaudeCode => semver::Version::new(0, 73, 0),
        AgentType::Codex => semver::Version::new(1, 8, 0),
        AgentType::OpenCode => semver::Version::new(1, 18, 27),
        _ => return Err(AcpError::protocol("该智能体尚不支持历史消息分叉")),
    };
    let supported = version
        .and_then(|version| semver::Version::parse(version).ok())
        .is_some_and(|version| version >= minimum);
    if !supported {
        return Err(AcpError::protocol(format!(
            "历史消息分叉需要智能体版本 {minimum} 或更新版本，请先更新智能体"
        )));
    }
    Ok(())
}

pub async fn resolve(
    agent: AgentType,
    target: ForkTarget,
) -> Result<(ForkPoint, Option<Vec<super::types::PromptInputBlock>>), AcpError> {
    if !supports_history(agent) {
        return Err(AcpError::protocol("该智能体尚不支持历史消息分叉"));
    }
    tokio::task::spawn_blocking(move || resolve_sync(agent, target))
        .await
        .map_err(|error| AcpError::protocol(format!("分叉消息读取失败：{error}")))?
}

fn resolve_sync(
    agent: AgentType,
    target: ForkTarget,
) -> Result<(ForkPoint, Option<Vec<super::types::PromptInputBlock>>), AcpError> {
    let detail = crate::parsers::parser_for_agent(agent)
        .get_conversation(&target.session_id)
        .map_err(|error| AcpError::protocol(format!("分叉历史读取失败：{error}")))?;
    let index = resolve_index(&detail.turns, &target)?;
    let replacement = target
        .edit
        .as_ref()
        .map(|edit| replacement_blocks(agent, &detail.turns[index], edit))
        .transpose()?;
    let mut point = ForkPoint {
        cursor_id: None,
        version: 1,
        edit_boundary: None,
        message_id: target.message_id,
        before_user_id: None,
        before_first_turn: None,
        message_fingerprint: None,
        message_occurrence: None,
        message_text: None,
    };
    let boundary = if target.edit.is_some() {
        edit_boundary(agent, (&detail.turns, index), &mut point)?
    } else {
        index
    };
    if agent == AgentType::Codex
        && point.before_user_id.is_none()
        && point.before_first_turn.is_none()
    {
        add_legacy_fingerprint(&detail.turns, boundary, &mut point);
    }
    Ok((point, replacement))
}

fn resolve_index(
    turns: &[crate::models::MessageTurn],
    target: &ForkTarget,
) -> Result<usize, AcpError> {
    turns
        .iter()
        .position(|turn| match &target.edit {
            Some(edit) => {
                if !matches!(turn.role, TurnRole::User) {
                    return false;
                }
                match turn.fork_message_id.as_deref() {
                    Some(native_id) => native_id == target.message_id,
                    None => turn.id == edit.turn_id && target.message_id == edit.turn_id,
                }
            }
            None => {
                matches!(turn.role, TurnRole::Assistant)
                    && turn.fork_message_id.as_deref() == Some(target.message_id.as_str())
            }
        })
        .ok_or_else(|| AcpError::protocol("分叉消息已变化或尚未保存，请刷新会话后重试"))
}

fn replacement_blocks(
    agent: AgentType,
    user: &crate::models::MessageTurn,
    edit: &EditMessage,
) -> Result<Vec<super::types::PromptInputBlock>, AcpError> {
    let has_images = user
        .blocks
        .iter()
        .any(|block| matches!(block, ContentBlock::Image { .. }));
    if !matches!(agent, AgentType::Codex | AgentType::ClaudeCode)
        || (edit.text.trim().is_empty() && !has_images)
    {
        return Err(AcpError::protocol("此消息不能编辑"));
    }
    let original = user
        .blocks
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Text { text } => Some(crate::user_memory::strip_user_context(text)),
            _ => None,
        })
        .filter(|text| !text.is_empty() && !crate::acp::conversation_title_summary::is_private_user_context(text))
        .collect::<Vec<_>>()
        .join("\n");
    if original != edit.original_text {
        return Err(AcpError::protocol("原消息内容已变化，请刷新会话"));
    }
    use super::types::PromptInputBlock as Input;
    let mut blocks = Vec::new();
    if !edit.text.trim().is_empty() {
        blocks.push(Input::Text {
            text: edit.text.clone(),
        });
    }
    for block in &user.blocks {
        match block {
            ContentBlock::Text { .. } => {}
            ContentBlock::Image {
                data,
                mime_type,
                uri,
            } => blocks.push(Input::Image {
                data: data.clone(),
                mime_type: mime_type.clone(),
                uri: uri.clone(),
                local_path: None,
            }),
            _ => return Err(AcpError::protocol("原消息含有无法重新发送的内容")),
        }
    }
    Ok(blocks)
}

fn edit_boundary(
    agent: AgentType,
    (turns, index): (&[crate::models::MessageTurn], usize),
    point: &mut ForkPoint,
) -> Result<usize, AcpError> {
    if agent == AgentType::ClaudeCode {
        if index == 0 {
            return Err(AcpError::protocol("远山原生分叉不支持首条消息之前的位置"));
        }
        let id = turns[index]
            .fork_message_id
            .as_deref()
            .ok_or_else(|| AcpError::protocol("原消息缺少原生游标，请刷新会话"))?;
        point.cursor_id = Some(format!("before:{id}"));
        return Ok(index);
    }
    point.edit_boundary = Some(true);
    point.before_user_id = turns[index].fork_message_id.clone();
    if point.before_user_id.is_some() {
        return Ok(index);
    }
    if !turns[..index]
        .iter()
        .any(|turn| matches!(turn.role, TurnRole::User))
    {
        point.before_first_turn = Some(true);
        return Ok(index);
    }
    // 旧历史按前一助手终点定位，不以用户消息序号猜测原生 ID。
    let previous = turns[..index]
        .iter()
        .rposition(|turn| {
            matches!(turn.role, TurnRole::Assistant) && turn.fork_message_id.is_some()
        })
        .ok_or_else(|| AcpError::protocol("旧历史缺少可靠的编辑位置，请刷新会话"))?;
    point.message_id = turns[previous].fork_message_id.clone().unwrap();
    Ok(previous)
}

fn add_legacy_fingerprint(
    turns: &[crate::models::MessageTurn],
    index: usize,
    point: &mut ForkPoint,
) {
    let text = turn_text(&turns[index].blocks);
    if text.is_empty() {
        return;
    }
    point.message_fingerprint = Some(format!("sha256:{:x}", Sha256::digest(text.as_bytes())));
    point.message_occurrence = Some(
        turns[..=index]
            .iter()
            .filter(|turn| {
                matches!(turn.role, TurnRole::Assistant) && turn_text(&turn.blocks) == text
            })
            .count(),
    );
    point.message_text = Some(text);
}

fn turn_text(blocks: &[ContentBlock]) -> String {
    blocks
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}
