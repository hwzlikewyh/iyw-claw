use sea_orm::{ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, Set};

use crate::db::entities::bot_group::run_step;
use crate::db::error::DbError;

use super::super::{MAX_HANDOFF_DEPTH, MAX_RUN_STEPS};

pub(super) const HANDOFF_LIMIT_REASON: &str = "Bot handoff limit reached";

// 已排队的成员不用重复唤醒。完成过的成员仍可接下一轮。
pub(super) async fn next_targets(
    conn: &impl ConnectionTrait,
    step: &run_step::Model,
    mut targets: Vec<i32>,
) -> Result<Vec<i32>, DbError> {
    targets.retain(|id| *id != step.bot_id);
    if !targets.is_empty() {
        let queued = run_step::Entity::find()
            .filter(run_step::Column::RunId.eq(step.run_id))
            .filter(run_step::Column::BotId.is_in(targets.iter().copied()))
            .filter(run_step::Column::Status.eq("queued"))
            .filter(run_step::Column::ParentStepId.is_not_null())
            .all(conn)
            .await?;
        // 初始成员按用户消息快照回复。其后只保留一个排队接力，投递时读取最新讨论。
        targets.retain(|id| !queued.iter().any(|item| item.bot_id == *id));
    }
    Ok(targets)
}

pub(super) fn handoff_limit_reached(step: &run_step::Model, total: usize, targets: &[i32]) -> bool {
    !targets.is_empty()
        && (step.handoff_depth >= MAX_HANDOFF_DEPTH || total + targets.len() > MAX_RUN_STEPS)
}

pub(super) async fn insert_handoff_step<C: ConnectionTrait>(
    conn: &C,
    parent: &run_step::Model,
    (bot_id, conversation_id, now): (i32, i32, chrono::DateTime<chrono::Utc>),
) -> Result<(), DbError> {
    run_step::ActiveModel {
        id: sea_orm::ActiveValue::NotSet,
        run_id: Set(parent.run_id),
        bot_id: Set(bot_id),
        conversation_id: Set(conversation_id),
        parent_step_id: Set(Some(parent.id)),
        handoff_depth: Set(parent.handoff_depth + 1),
        status: Set("queued".into()),
        baseline_turn_count: Set(0),
        connection_id: Set(None),
        claimed_at: Set(None),
        error: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
        completed_at: Set(None),
    }
    .insert(conn)
    .await?;
    Ok(())
}
