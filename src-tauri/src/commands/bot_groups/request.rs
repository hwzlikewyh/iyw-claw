use std::collections::{BTreeMap, HashSet};

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use serde::{Deserialize, Serialize};

use crate::acp::types::PromptInputBlock;
use crate::db::entities::bot_group::{profile, run, run_request, run_step};
use crate::db::error::DbError;

use crate::db::service::bot_group_service::MAX_GROUP_MEMBERS;
const MAX_ATTACHMENTS: usize = 16;
pub(crate) const MAX_REQUEST_BYTES: usize = 16 * 1024 * 1024;
const MAX_CONFIG_CHARS: usize = 256;
const CONFIG_KEYS: &[&str] = &[
    "model",
    "collaboration_mode",
    "context_window",
    "compaction_threshold",
    "reasoning_effort",
    "effort",
    "thought_level",
    "fast-mode",
    "fast",
    "fast_mode",
    "__iyw_response_style",
];

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MemberPreferences {
    pub bot_id: i32,
    pub agent_type: String,
    pub mode_id: Option<String>,
    pub config_values: BTreeMap<String, String>,
}

#[derive(Default, Deserialize, Serialize)]
struct Request {
    preferences: Vec<MemberPreferences>,
    attachments: Vec<PromptInputBlock>,
}

pub(super) struct MemberRequest {
    pub prefs: MemberPreferences,
    pub attachments: Vec<PromptInputBlock>,
}

pub(super) fn encode(
    preferences: Vec<MemberPreferences>,
    mut attachments: Vec<PromptInputBlock>,
) -> Result<String, DbError> {
    let mut seen = HashSet::new();
    if preferences.len() > MAX_GROUP_MEMBERS || attachments.len() > MAX_ATTACHMENTS {
        return Err(DbError::Validation("群成员或附件数量超过限制".into()));
    }
    for prefs in &preferences {
        if !seen.insert(prefs.bot_id) || !valid_preferences(prefs) {
            return Err(DbError::Validation("无效的群成员设置".into()));
        }
    }
    for (index, attachment) in attachments.iter_mut().enumerate() {
        normalize_attachment(attachment, index)?;
    }
    let json = serde_json::to_string(&Request {
        preferences,
        attachments,
    })
    .map_err(|_| DbError::Validation("无法保存群消息设置".into()))?;
    if json.len() > MAX_REQUEST_BYTES {
        return Err(DbError::Validation("群消息附件过大，请减小后重试".into()));
    }
    Ok(json)
}

fn valid_preferences(prefs: &MemberPreferences) -> bool {
    let valid = |value: &str| {
        !value.is_empty() && value.len() <= MAX_CONFIG_CHARS && !value.chars().any(char::is_control)
    };
    prefs.bot_id > 0
        && valid(&prefs.agent_type)
        && prefs.mode_id.as_deref().is_none_or(valid)
        && prefs
            .config_values
            .iter()
            .all(|(key, value)| CONFIG_KEYS.contains(&key.as_str()) && valid(value))
}

fn normalize_attachment(block: &mut PromptInputBlock, index: usize) -> Result<(), DbError> {
    match block {
        PromptInputBlock::Image {
            data,
            mime_type,
            uri,
            local_path,
        } if !data.is_empty() && mime_type.starts_with("image/") => {
            *uri = None;
            *local_path = None;
        }
        PromptInputBlock::Resource {
            uri, text, blob, ..
        } if text.is_some() || blob.is_some() => {
            *uri = format!("iyw-claw://embedded/bot-group/{index}");
        }
        _ => {
            return Err(DbError::Validation(
                "群聊只支持直接附加的图片和文件内容".into(),
            ))
        }
    }
    Ok(())
}

pub(super) async fn load(
    conn: &DatabaseConnection,
    step: &run_step::Model,
    bot: &profile::Model,
) -> Result<MemberRequest, DbError> {
    let stored = run_request::Entity::find_by_id(step.run_id)
        .one(conn)
        .await?;
    let request = match stored {
        Some(row) => serde_json::from_str::<Request>(&row.request_json)
            .map_err(|_| DbError::Validation("群消息设置损坏，已停止投递".into()))?,
        None => Request::default(),
    };
    let prefs = request
        .preferences
        .into_iter()
        .find(|p| p.bot_id == step.bot_id);
    if prefs
        .as_ref()
        .is_some_and(|p| p.agent_type != bot.agent_type)
    {
        return Err(DbError::Validation("成员智能体已变更，请重新发送".into()));
    }
    let mut prefs = prefs.unwrap_or_default();
    if let Some(model) = &bot.model_id {
        prefs
            .config_values
            .entry("model".into())
            .or_insert_with(|| model.clone());
    }
    let attachments = if !request.attachments.is_empty() && should_attach(conn, step).await? {
        request.attachments
    } else {
        Vec::new()
    };
    Ok(MemberRequest { prefs, attachments })
}

// 原始附件只提供给本次原始收件人，每位成员至多投递一次。
async fn should_attach(conn: &DatabaseConnection, step: &run_step::Model) -> Result<bool, DbError> {
    if step.parent_step_id.is_none() {
        return Ok(true);
    }
    let Some(row) = run::Entity::find_by_id(step.run_id).one(conn).await? else {
        return Ok(false);
    };
    let plan = crate::db::service::bot_group_service::RoundPlan::load(row.round_plan.as_deref())?;
    if !plan.is_some_and(|plan| plan.members.contains(&step.bot_id)) {
        return Ok(false);
    }
    let previous = run_step::Entity::find()
        .filter(run_step::Column::RunId.eq(step.run_id))
        .filter(run_step::Column::BotId.eq(step.bot_id))
        .filter(run_step::Column::Id.lt(step.id))
        .one(conn)
        .await?;
    Ok(previous.is_none())
}
