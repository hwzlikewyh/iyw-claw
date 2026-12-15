use crate::acp::types::PromptInputBlock;
use crate::commands::bot_groups::{self, BotGroupRunStartInput, MemberPreferences};
use crate::db::service::bot_group_service::{get_group, BotProfileInfo};
use crate::db::AppDatabase;
use crate::models::AutomationDraft;
use sea_orm::ConnectionTrait;
use serde::Deserialize;

#[derive(Debug, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Target {
    group_id: i32,
    topic_id: i32,
    bot_id: i32,
}

pub(crate) async fn resolve(
    conn: &impl ConnectionTrait,
    value: &serde_json::Value,
) -> Result<(Target, BotProfileInfo, String), String> {
    let target: Target = serde_json::from_value(value.clone()).map_err(|_| "Invalid Bot target")?;
    let group = get_group(conn, target.group_id)
        .await
        .map_err(|e| e.to_string())?;
    if group.conversation_id.is_some() {
        return Err("请选择群聊中的有效话题".into());
    }
    let topic = group
        .topics
        .iter()
        .find(|t| t.id == target.topic_id)
        .ok_or("群聊话题已失效")?;
    let label = format!("{} · {}", group.name, topic.title);
    let bot = group
        .members
        .into_iter()
        .map(|m| m.bot)
        .find(|b| b.enabled && b.id == target.bot_id)
        .ok_or("请重新选择群内已启用的 Bot")?;
    Ok((target, bot, label))
}

pub(crate) async fn bind(
    conn: &impl ConnectionTrait,
    draft: &mut AutomationDraft,
) -> Result<(), String> {
    let Some(value) = draft.config.get("bot_target") else {
        return Ok(());
    };
    let (_, bot, label) = resolve(conn, value).await?;
    draft.agent_type = bot.agent_type.as_wire().into_owned();
    draft.root_folder_id = None;
    draft.branch = None;
    draft.config["label_snapshot"] = serde_json::json!({
        "agent_label": format!("@{}", bot.name),
        "bot_avatar": bot.avatar,
        "folder_label": label,
    });
    let saved = draft
        .config
        .get("mode_id")
        .and_then(serde_json::Value::as_str);
    let mode = super::default_mode::scheduled_mode(bot.agent_type, saved);
    draft.config["mode_id"] = serde_json::json!(mode);
    draft.config["config_values"] = serde_json::json!({});
    Ok(())
}

pub(super) async fn reply_summary(
    db: &AppDatabase,
    task: &crate::models::AutomationRunInfo,
) -> Option<String> {
    use crate::db::entities::bot_group::message;
    use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder};

    let target: Target = serde_json::from_value(task.bot_target.clone()?).ok()?;
    let result = message::Entity::find()
        .filter(message::Column::RunId.eq(task.bot_group_run_id?))
        .filter(message::Column::TopicId.eq(target.topic_id))
        .filter(message::Column::BotId.eq(target.bot_id))
        .filter(message::Column::SenderKind.eq("bot"))
        .order_by_desc(message::Column::Id)
        .one(&db.conn)
        .await;
    match result {
        Ok(row) => row.map(|reply| reply.content),
        Err(error) => {
            tracing::warn!(run_id = task.id, %error, "Cannot read scheduled Bot reply");
            None
        }
    }
}

pub(super) async fn launch(
    db: &AppDatabase,
    id: i32,
    (config, prompt, blocks): (&serde_json::Value, String, Vec<PromptInputBlock>),
) -> Result<(), String> {
    let (target, bot, _) = resolve(&db.conn, &config["bot_target"]).await?;
    let saved = config.get("mode_id").and_then(serde_json::Value::as_str);
    let mut pref = MemberPreferences {
        bot_id: bot.id,
        agent_type: bot.agent_type.as_wire().into_owned(),
        mode_id: super::default_mode::scheduled_mode(bot.agent_type, saved).map(str::to_owned),
        ..Default::default()
    };
    if let Some(model) = bot.model_id {
        pref.config_values.insert("model".into(), model);
    }
    let request = BotGroupRunStartInput {
        rounds: None,
        replay_from: None,
        conversation_id: None,
        topic_id: target.topic_id,
        content: format!("@{} {}", bot.name, prompt),
        client_message_id: uuid::Uuid::new_v4().to_string(),
        preferences: vec![pref],
        attachments: blocks
            .into_iter()
            .filter(|b| !matches!(b, PromptInputBlock::Text { .. }))
            .collect(),
    };
    let run = bot_groups::start_targeted(db, request, Some((id, bot.id)))
        .await
        .map_err(|e| e.to_string())?;
    tracing::info!(
        automation_run = id,
        bot_run = run.id,
        topic_id = target.topic_id,
        "Scheduled Bot message accepted"
    );
    Ok(())
}
