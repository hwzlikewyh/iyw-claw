use std::sync::LazyLock;

use regex::Regex;
use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QuerySelect};
use serde::{Deserialize, Serialize};

use crate::db::entities::bot_group::{group, run_step};
use crate::db::error::DbError;

use super::super::audience;

const MAX_PLANNED_REPLIES: usize = 64;

static ROUND_REQUEST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?im)(?:吵架|吵|对聊|聊|辩论|讨论|对话|交流|加赛|交锋)[ \t]*(?:一下|个|上|满|再|共|一共|进行|持续|各自)?[ \t]*([0-9]{1,3}|[一二两三四五六七八九十]{1,3})[ \t]*个?[ \t]*(?:回合|轮)|\b(?:debate|discuss|argue|exchange|talk|chat)\s+(?:for\s+)?([0-9]{1,3})[ \t]+rounds?\b",
    ).expect("valid round request pattern")
});

#[derive(Deserialize, Serialize)]
pub(crate) struct RoundPlan {
    pub rounds: usize,
    pub members: Vec<i32>,
}

impl RoundPlan {
    pub(crate) fn load(value: Option<&str>) -> Result<Option<Self>, DbError> {
        let Some(value) = value else {
            return Ok(None);
        };
        let plan: Self = serde_json::from_str(value).map_err(|_| invalid())?;
        let unique: std::collections::HashSet<_> = plan.members.iter().collect();
        if unique.len() != plan.members.len()
            || plan.rounds < 2
            || plan.members.len() < 2
            || plan.total() > MAX_PLANNED_REPLIES
        {
            return Err(invalid());
        }
        Ok(Some(plan))
    }

    pub(super) fn save(&self) -> Result<String, DbError> {
        serde_json::to_string(self).map_err(|_| invalid())
    }

    pub(crate) fn total(&self) -> usize {
        self.rounds.saturating_mul(self.members.len())
    }

    pub(super) async fn next(
        &self,
        conn: &impl ConnectionTrait,
        (group, step, output): (&group::Model, &run_step::Model, &str),
    ) -> Result<(Vec<i32>, Option<&'static str>), DbError> {
        let index = step.handoff_depth as usize + 1;
        if index >= self.total() {
            return Ok((vec![], None));
        }
        let enabled = audience::member_ids(conn, group.id).await?;
        if self.members.iter().any(|id| !enabled.contains(id)) {
            return Ok((vec![], Some("BOT_ROUNDS_ROSTER_CHANGED")));
        }
        let round_start = (index - index % self.members.len()) as i32;
        let spoken = run_step::Entity::find()
            .select_only()
            .column(run_step::Column::BotId)
            .filter(run_step::Column::RunId.eq(step.run_id))
            .filter(run_step::Column::HandoffDepth.gte(round_start))
            .into_tuple::<i32>()
            .all(conn)
            .await?;
        let mentioned = audience::for_reply(conn, group, output).await?;
        let available = |id: &i32| self.members.contains(id) && !spoken.contains(id);
        let next = mentioned
            .into_iter()
            .chain(self.members.iter().copied())
            .find(|id| *id != step.bot_id && available(id))
            .ok_or_else(invalid)?;
        Ok((vec![next], None))
    }
}

pub(super) async fn for_user(
    conn: &impl ConnectionTrait,
    group: &group::Model,
    (text, explicit): (&str, Option<usize>),
) -> Result<Option<RoundPlan>, DbError> {
    if group.conversation_id.is_some() {
        return Ok(None);
    }
    let Some(requested) = explicit.or_else(|| requested_rounds(text)) else {
        return Ok(None);
    };
    let members = audience::round_members(conn, group, text).await?;
    if members.len() < 2 {
        return Err(DbError::Validation("BOT_ROUNDS_MEMBERS".into()));
    }
    if requested < 2 || requested > MAX_PLANNED_REPLIES / members.len() {
        return Err(DbError::Validation("BOT_ROUNDS_LIMIT".into()));
    }
    Ok(Some(RoundPlan {
        rounds: requested,
        members,
    }))
}

fn requested_rounds(text: &str) -> Option<usize> {
    let prose = audience::visible_prose(text);
    let captures = ROUND_REQUEST.captures(&prose)?;
    let prefix = prose[..captures.get(0)?.start()].trim_end();
    if [
        "不", "不要", "别", "无需", "不用", "禁止", "not", "don't", "do not",
    ]
    .iter()
    .any(|term| prefix.ends_with(*term))
    {
        return None;
    }
    count(captures.get(1).or_else(|| captures.get(2))?.as_str()).filter(|n| *n >= 2)
}

fn count(value: &str) -> Option<usize> {
    if let Ok(number) = value.parse() {
        return Some(number);
    }
    let digit = |ch: char| {
        "一二三四五六七八九"
            .chars()
            .position(|n| n == if ch == '两' { '二' } else { ch })
            .map(|i| i + 1)
    };
    if let Some((prefix, suffix)) = value.split_once('十') {
        let tens = prefix.chars().next().and_then(digit).unwrap_or(1);
        return Some(tens * 10 + suffix.chars().next().and_then(digit).unwrap_or(0));
    }
    value.chars().next().and_then(digit)
}

fn invalid() -> DbError {
    DbError::Validation("Invalid Bot discussion plan".into())
}
