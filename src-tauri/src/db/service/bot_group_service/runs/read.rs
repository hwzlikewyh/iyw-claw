use sea_orm::{
    ColumnTrait, DatabaseConnection, DbBackend, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
    Statement,
};

use crate::db::entities::bot_group::{profile, run, run_step};
use crate::db::entities::{conversation, folder};
use crate::db::error::DbError;

use super::super::profiles::profile_info;
use super::super::BotGroupRunInfo;
use super::super::BotGroupRunStepInfo;
use super::super::BotWorkspace;

const RUN_HISTORY_LIMIT: u64 = 20;

// 每个成员工作区最多派发一个步骤，先接管上次退出时尚未结算的请求。
pub(crate) async fn pending_steps(
    conn: &DatabaseConnection,
) -> Result<Vec<run_step::Model>, DbError> {
    let query = Statement::from_string(
        DbBackend::Sqlite,
        "
        WITH pending AS (
            SELECT s.id, ROW_NUMBER() OVER (
                PARTITION BY c.folder_id ORDER BY (s.status = 'queued'), s.id
            ) AS position
            FROM bot_group_run_step s
            JOIN bot_group_run r ON r.id = s.run_id
            JOIN conversation c ON c.id = s.conversation_id
            WHERE r.state IN ('running','waiting')
              AND s.status IN ('queued','starting','running','waiting')
        )
        SELECT s.* FROM bot_group_run_step s JOIN pending p ON p.id = s.id
        WHERE p.position = 1 ORDER BY s.id
    ",
    );
    Ok(run_step::Entity::find()
        .from_raw_sql(query)
        .all(conn)
        .await?)
}

pub async fn get_active_runs(
    conn: &DatabaseConnection,
    topic_id: i32,
) -> Result<Vec<BotGroupRunInfo>, DbError> {
    let rows = run::Entity::find()
        .filter(run::Column::TopicId.eq(topic_id))
        .filter(run::Column::State.is_in(["running", "waiting"]))
        .order_by_asc(run::Column::Id)
        .all(conn)
        .await?;
    let mut result = Vec::with_capacity(rows.len());
    for row in rows {
        result.push(get_run(conn, row.id).await?);
    }
    Ok(result)
}

pub async fn get_run_history(
    conn: &DatabaseConnection,
    topic_id: i32,
) -> Result<Vec<BotGroupRunInfo>, DbError> {
    let rows = run::Entity::find()
        .filter(run::Column::TopicId.eq(topic_id))
        .order_by_desc(run::Column::Id)
        .limit(RUN_HISTORY_LIMIT)
        .all(conn)
        .await?;
    let mut result = Vec::with_capacity(rows.len());
    for row in rows {
        result.push(get_run(conn, row.id).await?);
    }
    result.reverse();
    Ok(result)
}

pub(super) async fn get_run(
    conn: &DatabaseConnection,
    run_id: i32,
) -> Result<BotGroupRunInfo, DbError> {
    let row = run::Entity::find_by_id(run_id)
        .one(conn)
        .await?
        .ok_or_else(|| DbError::NotFound(format!("Bot group run {run_id}")))?;
    let step_rows = run_step::Entity::find()
        .filter(run_step::Column::RunId.eq(run_id))
        .order_by_asc(run_step::Column::Id)
        .all(conn)
        .await?;
    let steps = step_info(conn, step_rows).await?;
    let plan = super::RoundPlan::load(row.round_plan.as_deref())?;
    Ok(BotGroupRunInfo {
        id: row.id,
        topic_id: row.topic_id,
        root_message_id: row.root_message_id,
        rounds: plan.as_ref().map(|p| p.rounds),
        members_per_round: plan.map(|p| p.members.len()),
        state: row.state,
        created_at: row.created_at,
        updated_at: row.updated_at,
        completed_at: row.completed_at,
        failure: row.failure,
        steps,
    })
}

async fn step_info(
    conn: &DatabaseConnection,
    rows: Vec<run_step::Model>,
) -> Result<Vec<BotGroupRunStepInfo>, DbError> {
    let bots = profile::Entity::find()
        .filter(profile::Column::Id.is_in(rows.iter().map(|row| row.bot_id)))
        .all(conn)
        .await?;
    let sessions = conversation::Entity::find()
        .filter(conversation::Column::Id.is_in(rows.iter().map(|row| row.conversation_id)))
        .find_also_related(folder::Entity)
        .all(conn)
        .await?;
    let mut steps = Vec::with_capacity(rows.len());
    for step in rows {
        let bot = bots
            .iter()
            .find(|bot| bot.id == step.bot_id)
            .ok_or_else(|| DbError::NotFound(format!("Bot profile {}", step.bot_id)))?;
        let workspace = sessions
            .iter()
            .find(|(session, _)| session.id == step.conversation_id)
            .and_then(|(_, folder)| folder.as_ref())
            .filter(|folder| {
                folder.kind == folder::FolderKind::BotGroup && folder.deleted_at.is_none()
            })
            .map(BotWorkspace::from);
        steps.push(BotGroupRunStepInfo {
            id: step.id,
            run_id: step.run_id,
            bot: profile_info(bot.clone())?,
            conversation_id: step.conversation_id,
            workspace,
            parent_step_id: step.parent_step_id,
            handoff_depth: step.handoff_depth,
            status: step.status,
            baseline_turn_count: step.baseline_turn_count,
            connection_id: step.connection_id,
            claimed_at: step.claimed_at,
            error: step.error,
            created_at: step.created_at,
            updated_at: step.updated_at,
            completed_at: step.completed_at,
        });
    }
    Ok(steps)
}
