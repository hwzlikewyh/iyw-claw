use sea_orm::{ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, Set};

use crate::db::entities::bot_group::run_step;
use crate::db::error::DbError;

use super::super::{MAX_HANDOFF_DEPTH, MAX_RUN_STEPS};

// 同一条用户消息只唤醒每个成员一次，避免自我提及、并行重复接力和循环。
pub(super) async fn unaddressed_targets(
    conn: &impl ConnectionTrait,
    run_id: i32,
    mut targets: Vec<i32>,
) -> Result<Vec<i32>, DbError> {
    if !targets.is_empty() {
        let scheduled = run_step::Entity::find()
            .filter(run_step::Column::RunId.eq(run_id))
            .all(conn)
            .await?;
        targets.retain(|id| !scheduled.iter().any(|step| step.bot_id == *id));
    }
    Ok(targets)
}

pub(super) fn handoff_limit_reached(step: &run_step::Model, total: usize, targets: &[i32]) -> bool {
    !targets.is_empty()
        && (step.handoff_depth >= MAX_HANDOFF_DEPTH || total + targets.len() > MAX_RUN_STEPS)
}

pub(super) async fn insert_handoff_step<C: ConnectionTrait>(
    conn: &C,
    run_id: i32,
    bot_id: i32,
    conversation_id: i32,
    parent_step_id: i32,
    depth: i32,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<(), DbError> {
    run_step::ActiveModel {
        id: sea_orm::ActiveValue::NotSet,
        run_id: Set(run_id),
        bot_id: Set(bot_id),
        conversation_id: Set(conversation_id),
        parent_step_id: Set(Some(parent_step_id)),
        handoff_depth: Set(depth),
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
