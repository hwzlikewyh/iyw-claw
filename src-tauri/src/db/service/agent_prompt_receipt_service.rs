use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, DatabaseConnection, EntityTrait, QueryFilter,
    QueryOrder, Set,
};

use crate::acp::{AgentInputItem, AgentInputPayload, AgentInputStatus, AgentInputStrategy};
use crate::db::{entities::agent_input_outbox, error::DbError};
use crate::models::AgentType;

use super::{agent_input_ordering_service, agent_input_outbox_service};

pub struct PromptReceipt {
    pub id: String,
    pub conversation_id: i32,
    pub connection_id: String,
    pub generation: i64,
    pub session_id: String,
    pub model: Option<String>,
    pub agent_type: AgentType,
    pub payload: AgentInputPayload,
}

pub async fn record(conn: &DatabaseConnection, receipt: PromptReceipt) -> Result<(), DbError> {
    let _guard = agent_input_ordering_service::lock().await;
    if let Some(existing) = agent_input_outbox_service::get(conn, &receipt.id).await? {
        validate_existing(&existing, &receipt)?;
        agent_input_outbox::ActiveModel {
            id: Set(receipt.id.clone()),
            payload_json: Set(receipt_payload(&existing.payload, &receipt)?),
            ..Default::default()
        }
        .update(conn)
        .await?;
        return Ok(());
    }
    let txn = crate::db::begin_sqlite_write(conn).await?;
    let sort_index =
        agent_input_ordering_service::next_sort_index(&txn, receipt.conversation_id).await?;
    receipt_model(&receipt, sort_index)?.insert(&txn).await?;
    txn.commit().await?;
    tracing::info!(
        conversation_id = receipt.conversation_id,
        generation = receipt.generation,
        "[agent-input] prompt receipt persisted before dispatch"
    );
    Ok(())
}

fn receipt_model(
    receipt: &PromptReceipt,
    sort_index: i64,
) -> Result<agent_input_outbox::ActiveModel, DbError> {
    let payload = receipt_payload(&receipt.payload, receipt)?;
    let agent = serde_json::to_value(receipt.agent_type)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .ok_or_else(|| DbError::Validation("invalid agent type".into()))?;
    let now = Utc::now();
    Ok(agent_input_outbox::ActiveModel {
        id: Set(receipt.id.clone()),
        conversation_id: Set(receipt.conversation_id),
        connection_id: Set(Some(receipt.connection_id.clone())),
        target_turn_generation: Set(Some(receipt.generation)),
        agent_type: Set(agent),
        payload_json: Set(payload),
        // 普通发送只写回执，不经过 Waiting，避免队列再次派发。
        strategy: Set(None),
        status: Set(AgentInputStatus::Dispatching.as_str().into()),
        dispatch_attempt: Set(1),
        sort_index: Set(sort_index),
        created_at: Set(now),
        dispatched_at: Set(Some(now)),
        ..Default::default()
    })
}

fn validate_existing(item: &AgentInputItem, receipt: &PromptReceipt) -> Result<(), DbError> {
    if item.conversation_id != receipt.conversation_id
        || item.agent_type != receipt.agent_type
        || item.connection_id.as_deref() != Some(receipt.connection_id.as_str())
        || item.target_turn_generation != Some(receipt.generation)
    {
        return Err(DbError::Validation(
            "prompt message id belongs to another conversation".into(),
        ));
    }
    let same_blocks = serde_json::to_value(&item.payload.blocks).ok()
        == serde_json::to_value(&receipt.payload.blocks).ok();
    if !same_blocks || item.status != AgentInputStatus::Dispatching || item.strategy.is_none() {
        return Err(DbError::Validation(
            "prompt message id was already submitted".into(),
        ));
    }
    Ok(())
}

fn receipt_payload(input: &AgentInputPayload, receipt: &PromptReceipt) -> Result<String, DbError> {
    let mut payload =
        serde_json::to_value(input).map_err(|error| DbError::Validation(error.to_string()))?;
    // 私有回执信息留在已有 JSON 内，不改变客户端载荷或数据库结构。
    payload["_iyw_session_id"] = receipt.session_id.as_str().into();
    if let Some(model) = &receipt.model {
        payload["_iyw_model"] = model.as_str().into();
    }
    serde_json::to_string(&payload).map_err(|error| DbError::Validation(error.to_string()))
}

#[derive(serde::Deserialize)]
struct ReceiptScope {
    #[serde(default, rename = "_iyw_session_id")]
    session_id: Option<String>,
    #[serde(default, rename = "_iyw_model")]
    model: Option<String>,
}

pub(super) struct VisibleSessions {
    current_id: Option<String>,
    segments: Vec<crate::db::entities::conversation_session_segment::Model>,
}

impl VisibleSessions {
    pub(super) fn includes(&self, row: &agent_input_outbox::Model) -> bool {
        use super::conversation_session_segment_service::MODE_FULL_FORK;
        let Ok(scope) = serde_json::from_str::<ReceiptScope>(&row.payload_json) else {
            return false;
        };
        if let Some(id) = scope.session_id.as_deref() {
            return self.current_id.as_deref() == Some(id)
                || self.segments.iter().any(|s| s.external_id.as_deref() == Some(id));
        }
        // 旧回执无原生会话 ID。分叉后只显示创建于当前可见会话段的输入。
        !self.segments.iter().any(|s| s.history_mode == MODE_FULL_FORK)
            || self.segments.iter().any(|s| s.created_at <= row.created_at
                && s.closed_at.is_none_or(|end| row.created_at < end))
    }
}

pub(super) async fn visible_sessions(
    conn: &DatabaseConnection,
    conversation_id: i32,
) -> Result<VisibleSessions, DbError> {
    let summary = super::conversation_service::get_by_id(conn, conversation_id).await?;
    let segments = super::conversation_session_segment_service::visible_history(conn, &summary).await?;
    Ok(VisibleSessions { current_id: summary.external_id, segments })
}

pub async fn fail_dispatch(
    conn: &DatabaseConnection,
    target: (&str, i64),
    error: &str,
) -> Result<(), DbError> {
    let rows =
        agent_input_outbox_service::list_dispatching_for_turn(conn, target.0, target.1).await?;
    for row in rows.into_iter().filter(|row| row.strategy.is_none()) {
        agent_input_outbox_service::transition_status(
            conn,
            &row.id,
            AgentInputStatus::Dispatching,
            AgentInputStatus::Failed,
            Some(error.to_owned()),
        )
        .await?;
    }
    Ok(())
}

pub async fn list_history(
    conn: &DatabaseConnection,
    conversation_id: i32,
) -> Result<Vec<(AgentInputItem, Option<String>)>, DbError> {
    let sessions = visible_sessions(conn, conversation_id).await?;
    let rows = agent_input_outbox::Entity::find()
        .filter(agent_input_outbox::Column::ConversationId.eq(conversation_id))
        .filter(agent_input_outbox::Column::DeletedAt.is_null())
        .filter(agent_input_outbox::Column::DispatchedAt.is_not_null())
        .filter(agent_input_outbox::Column::Status.is_in([
            AgentInputStatus::Dispatching.as_str(),
            AgentInputStatus::Consumed.as_str(),
            AgentInputStatus::Failed.as_str(),
        ]))
        .filter(
            Condition::any()
                .add(agent_input_outbox::Column::Strategy.is_null())
                .add(
                    agent_input_outbox::Column::Strategy
                        .eq(AgentInputStrategy::DeferredNext.as_str()),
                ),
        )
        .order_by_asc(agent_input_outbox::Column::DispatchedAt)
        .order_by_asc(agent_input_outbox::Column::CreatedAt)
        .all(conn)
        .await?;
    rows.into_iter()
        .filter(|row| sessions.includes(row))
        .map(|row| {
            let model = serde_json::from_str::<ReceiptScope>(&row.payload_json)
                .ok().and_then(|scope| scope.model);
            Ok((agent_input_outbox_service::parse_model(row)?, model))
        })
        .collect()
}
