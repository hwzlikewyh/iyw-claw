use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QueryOrder};

use crate::db::entities::bot_group::{group, message, run, run_request, run_step};
use crate::db::error::DbError;

use super::RoundPlan;

pub(super) struct Replay {
    pub content: String,
    pub request: String,
    pub bots: Vec<i32>,
    pub plan: Option<RoundPlan>,
}

pub(super) async fn load(
    conn: &impl ConnectionTrait,
    topic_id: i32,
    root_id: i32,
) -> Result<Replay, DbError> {
    let source = message::Entity::find_by_id(root_id)
        .filter(message::Column::TopicId.eq(topic_id))
        .filter(message::Column::SenderKind.eq("user"))
        .one(conn)
        .await?
        .ok_or_else(missing)?;
    let id = source.run_id.ok_or_else(missing)?;
    let original = run::Entity::find_by_id(id)
        .filter(run::Column::RootMessageId.eq(root_id))
        .filter(run::Column::TopicId.eq(topic_id))
        .one(conn)
        .await?
        .ok_or_else(missing)?;
    if super::scheduled::is_scheduled(conn, id).await? {
        return Err(DbError::Validation("BOT_REPLAY_SCHEDULED".into()));
    }
    let request = run_request::Entity::find_by_id(id)
        .one(conn)
        .await?
        .ok_or_else(missing)?;
    let bots = run_step::Entity::find()
        .filter(run_step::Column::RunId.eq(id))
        .filter(run_step::Column::ParentStepId.is_null())
        .order_by_asc(run_step::Column::Id)
        .all(conn)
        .await?
        .into_iter()
        .map(|row| row.bot_id)
        .collect::<Vec<_>>();
    if bots.is_empty() {
        return Err(missing());
    }
    Ok(Replay {
        content: source.content,
        request: request.request_json,
        bots,
        plan: RoundPlan::load(original.round_plan.as_deref())?,
    })
}

impl Replay {
    pub(super) async fn check(
        &mut self,
        conn: &impl ConnectionTrait,
        group: &group::Model,
        content: &str,
    ) -> Result<(), DbError> {
        let allowed = self
            .plan
            .as_ref()
            .map_or(self.bots.as_slice(), |plan| plan.members.as_slice());
        let enabled = super::super::audience::member_ids(conn, group.id).await?;
        if allowed.iter().any(|id| !enabled.contains(id)) {
            return Err(member_changed());
        }
        if content.is_empty() || content == self.content {
            return Ok(());
        }
        let addressed = super::super::audience::explicit_targets(conn, group, content).await?;
        if !addressed.is_empty()
            && (addressed.len() != allowed.len()
                || addressed.iter().any(|id| !allowed.contains(id)))
        {
            return Err(member_changed());
        }
        self.content = content.to_owned();
        Ok(())
    }
}

fn member_changed() -> DbError {
    DbError::Validation("BOT_REPLAY_MEMBER_CHANGED".into())
}

fn missing() -> DbError {
    DbError::NotFound("Bot message replay source".into())
}
