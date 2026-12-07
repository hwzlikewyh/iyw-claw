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
    let index = detail
        .turns
        .iter()
        .position(|turn| {
            matches!(turn.role, TurnRole::Assistant)
                && turn.fork_message_id.as_deref() == Some(target.message_id.as_str())
        })
        .ok_or_else(|| AcpError::protocol("分叉消息已变化或尚未保存，请刷新会话后重试"))?;
    let replacement = target
        .edit
        .as_ref()
        .map(|edit| {
            if !matches!(agent, AgentType::Codex | AgentType::ClaudeCode)
                || edit.text.trim().is_empty()
            {
                return Err(AcpError::protocol("此消息不能编辑"));
            }
            let user = detail
                .turns
                .get(index + 1)
                .filter(|t| matches!(t.role, TurnRole::User) && t.id == edit.turn_id)
                .ok_or_else(|| AcpError::protocol("原消息的位置已变化，请刷新会话"))?;
            let original = user
                .blocks
                .iter()
                .filter_map(|b| match b {
                    ContentBlock::Text { text } => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            if original != edit.original_text {
                return Err(AcpError::protocol("原消息内容已变化，请刷新会话"));
            }
            use super::types::PromptInputBlock as Input;
            let mut blocks = vec![Input::Text {
                text: edit.text.clone(),
            }];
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
        })
        .transpose()?;
    let mut point = ForkPoint {
        version: 1,
        message_id: target.message_id,
        message_fingerprint: None,
        message_occurrence: None,
        message_text: None,
    };
    // 星河旧历史没有原生 item ID，适配器支持正文指纹及全历史出现序号定位。
    if agent == AgentType::Codex {
        let text = turn_text(&detail.turns[index].blocks);
        if !text.is_empty() {
            point.message_fingerprint =
                Some(format!("sha256:{:x}", Sha256::digest(text.as_bytes())));
            point.message_occurrence = Some(
                detail.turns[..=index]
                    .iter()
                    .filter(|turn| {
                        matches!(turn.role, TurnRole::Assistant) && turn_text(&turn.blocks) == text
                    })
                    .count(),
            );
            point.message_text = Some(text);
        }
    }
    Ok((point, replacement))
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
