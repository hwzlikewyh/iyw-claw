use crate::commands::bot_groups::{
    create_bot_group_core, create_bot_profile_core, list_bot_profiles_core, BotGroupCreateInput,
    BotProfileInput,
};
use crate::db::{service::bot_group_service::BotCapabilityCeiling, AppDatabase};
use serde_json::{json, Value};

pub(super) async fn list(db: &AppDatabase, input: Value) -> Result<Value, String> {
    #[derive(Default, serde::Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Options {
        #[serde(default)]
        include_groups: bool,
    }
    let options: Options = super::parse_empty(input)?;
    let profiles = list_bot_profiles_core(db)
        .await
        .map_err(|e| e.to_string())?;
    let bots: Vec<_> = profiles
        .iter()
        .map(|bot| {
            json!({
                "id":bot.id,"name":bot.name,"agentType":bot.agent_type,"enabled":bot.enabled,
                "avatar":bot.avatar,"modelId":bot.model_id
            })
        })
        .collect();
    let mut result = json!({"bots":bots});
    if options.include_groups {
        let groups = crate::commands::bot_groups::list_bot_groups_core(db)
            .await
            .map_err(|e| e.to_string())?;
        result["groups"] = Value::Array(
            groups
                .into_iter()
                .map(|group| {
                    let bot_ids: Vec<_> = group
                        .members
                        .iter()
                        .filter(|m| m.bot.enabled)
                        .map(|m| m.bot.id)
                        .collect();
                    let topics: Vec<_> = group
                        .topics
                        .iter()
                        .map(|t| json!({"id": t.id, "title": t.title}))
                        .collect();
                    json!({"id": group.id, "name": group.name, "botIds": bot_ids,
                        "memberIds": group.members.iter().map(|m|m.bot.id).collect::<Vec<_>>(),
                        "replyMode": group.reply_mode, "selectedBotId": group.selected_bot_id, "topics": topics})
                })
                .collect(),
        );
    }
    Ok(result)
}

pub(super) async fn create(db: &AppDatabase, input: Value) -> Result<Value, String> {
    let mut profile: BotProfileInput = super::parse(input)?;
    // 网关只创建角色，后续由用户在 Bot 设置中选择本机权限。
    profile.capabilities = BotCapabilityCeiling {
        host_read: false,
        host_write: false,
        terminal: false,
        mcp: false,
    };
    let bot = create_bot_profile_core(db, profile)
        .await
        .map_err(|e| e.to_string())?;
    Ok(json!({"id":bot.id,"name":bot.name,"modelId":bot.model_id,"avatar":bot.avatar}))
}

pub(super) async fn group(db: &AppDatabase, input: Value) -> Result<Value, String> {
    let group: BotGroupCreateInput = super::parse(input)?;
    if group.folder_path.is_some() || group.folder_id.is_none() {
        return Err("Select an existing project by folderId".into());
    }
    let result = create_bot_group_core(db, group)
        .await
        .map_err(|e| e.to_string())?;
    Ok(
        json!({"id":result.id,"name":result.name,"members":result.members.len(),
        "topicId":result.topics.first().map(|topic|topic.id)}),
    )
}
