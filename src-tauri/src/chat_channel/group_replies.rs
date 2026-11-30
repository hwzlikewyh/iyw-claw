use sea_orm::DatabaseConnection;
use serde_json::Value;

use super::types::IncomingCommand;
use crate::db::service::{
    chat_channel_message_log_service, chat_channel_service, chat_channel_target_service,
    conversation_binding_service,
};

pub(crate) const CONFIG_KEY: &str = "group_auto_reply_enabled";
pub(super) const RECEIVE_ONLY: &str = "iyw_receive_only";

pub(crate) fn enabled(config: &Value) -> bool {
    config.as_object().is_some_and(|fields| {
        fields.get(CONFIG_KEY).is_none_or(|value| value.as_bool() == Some(true))
    })
}

pub(crate) fn policy_only_edit(current: &str, updated: &str) -> bool {
    let (Ok(mut before), Ok(mut after)) = (
        super::config_patch::parse_config_object(current),
        super::config_patch::parse_config_object(updated),
    ) else { return false };
    let previous = before.remove(CONFIG_KEY);
    let next = after.remove(CONFIG_KEY);
    previous != next && before == after
}

pub(crate) fn applies(cmd: &IncomingCommand) -> bool {
    cmd.target.thread_kind.as_deref() == Some("wecom_ai_bot")
        && conversation_binding_service::chat_type_value(&cmd.metadata) != Some(false)
}

pub(super) async fn receive_only(db: &DatabaseConnection, cmd: &IncomingCommand) -> bool {
    if !applies(cmd) {
        return false;
    }
    if cmd.metadata[RECEIVE_ONLY] == true {
        return true;
    }
    match chat_channel_service::get_by_id(db, cmd.channel_id).await {
        Ok(Some(channel)) => {
            let config = serde_json::from_str(&channel.config_json).unwrap_or(Value::Null);
            !channel.enabled || !enabled(&config)
        }
        result => {
            tracing::warn!(channel_id = cmd.channel_id, query_failed = result.is_err(),
                "[ChatChannel] could not read group reply policy; recording inbound only");
            true
        }
    }
}

pub(super) async fn record(db: &DatabaseConnection, cmd: &IncomingCommand) {
    let target = chat_channel_target_service::upsert(
        db, &cmd.target, chat_channel_target_service::TargetMetadata {
            display_name: "消息会话",
            target_kind: "wecom_ai_bot",
            source: chat_channel_target_service::SOURCE_RECEIVE_ONLY,
            is_default: false,
        },
    ).await;
    let target_id = match target {
        Ok(target) => Some(target.target_id),
        Err(error) => {
            tracing::warn!(channel_id = cmd.channel_id, error = %error,
                "[ChatChannel] receiving group message without registered target");
            None
        }
    };
    if let Err(error) = chat_channel_message_log_service::log_inbound(db, cmd, target_id).await {
        tracing::error!(channel_id = cmd.channel_id, trace_id = %cmd.message_trace_id, error = %error,
            "[ChatChannel] failed to persist receive-only group message");
    }
}
