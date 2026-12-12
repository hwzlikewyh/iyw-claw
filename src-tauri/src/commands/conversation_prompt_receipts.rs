use crate::acp::{AgentInputItem, UserMessageBlock};
use crate::app_error::AppCommandError;
use crate::db::service::agent_prompt_receipt_service;
use crate::models::{ContentBlock, MessageTurn, TurnRole};

pub(super) async fn merge(
    conn: &sea_orm::DatabaseConnection,
    conversation_id: i32,
    turns: &mut Vec<MessageTurn>,
) -> Result<(), AppCommandError> {
    let items = agent_prompt_receipt_service::list_history(conn, conversation_id)
        .await
        .map_err(AppCommandError::from)?;
    let mut restored = 0;
    let mut matched = std::collections::HashSet::new();
    for (index, (item, model)) in items.iter().enumerate() {
        let mut user = user_turn(item);
        user.model = model.clone();
        let end = items
            .get(index + 1)
            .map(|(next, _)| next.dispatched_at.unwrap_or(next.created_at));
        let signature = super::sig_from_turn_blocks(&user.blocks);
        let existing = turns.iter().enumerate().position(|(position, turn)| {
            !matched.contains(&position)
                && matches!(turn.role, TurnRole::User)
                && (turn.id == item.id
                    || (turn.timestamp >= user.timestamp
                        && end.is_none_or(|end| turn.timestamp < end)
                        && super::sig_from_turn_blocks(&turn.blocks) == signature))
        });
        if let Some(position) = existing {
            matched.insert(position);
            turns[position].id = item.id.clone();
            // 内容匹配后保留回执元数据，补齐原生 URL 图片缺失的 MIME。
            turns[position].blocks = user.blocks;
            turns[position].model = user.model;
        } else {
            matched.insert(turns.len());
            turns.push(user);
            restored += 1;
        }
    }
    if restored > 0 {
        turns.sort_by_key(|turn| turn.timestamp);
        tracing::info!(
            conversation_id,
            restored,
            "[conversation-history] restored inputs missing from native transcript"
        );
    }
    Ok(())
}

fn user_turn(item: &AgentInputItem) -> MessageTurn {
    let blocks = crate::acp::user_blocks_from_prompt(&item.payload.blocks)
        .into_iter()
        .map(|block| match block {
            UserMessageBlock::Text { text } => ContentBlock::Text {
                text: crate::user_memory::strip_user_context(&text),
            },
            UserMessageBlock::Image {
                data,
                mime_type,
                uri,
            } => ContentBlock::Image {
                data,
                mime_type,
                uri,
            },
        })
        .collect();
    MessageTurn {
        id: item.id.clone(),
        fork_message_id: None,
        role: TurnRole::User,
        blocks,
        timestamp: item.dispatched_at.unwrap_or(item.created_at),
        usage: None,
        duration_ms: None,
        model: None,
        completed_at: None,
    }
}
