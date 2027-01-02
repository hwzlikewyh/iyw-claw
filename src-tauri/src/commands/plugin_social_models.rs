use super::{plugin_app_context::load_workspace, plugin_app_tools::plugin_error};
use crate::acp::{
    model_availability, model_catalog,
    model_gateway::{model_channels, route_groups},
};
use crate::commands::{iyw_account, mcp_cli_config};
use crate::db::{entities::plugin_app_instance::Model as Instance, AppDatabase};
use crate::models::AgentType;
use crate::plugin_runtime::types::PluginInvokeError;
use serde_json::{json, Value};

const MAX_ID: usize = 256;
const MAX_LABEL: usize = 100;

fn invalid(message: &'static str) -> PluginInvokeError {
    plugin_error("plugin_app_invalid", message)
}

pub(super) async fn ensure_scope(db: &AppDatabase, scope: &str) -> Result<(), PluginInvokeError> {
    let active = mcp_cli_config::account_scope(&db.conn).await.ok();
    if active.as_deref() != Some(scope) {
        return Err(invalid("当前账号或组织已变化，请重新打开插件"));
    }
    Ok(())
}

fn option(id: &str, label: &str, kind: &str) -> Value {
    let name: String = label
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_LABEL)
        .collect();
    let fallback = if kind == "group" {
        "未命名路由组"
    } else {
        "未命名模型"
    };
    let name = if name.is_empty() || name == id {
        fallback
    } else {
        &name
    };
    json!({"value":id, "name":name, "kind":kind})
}

// 每次运行按账号从服务端预检一次，逐步调用时继续遵守本机已同步的禁用与能力变化。
pub(crate) fn active(agent: AgentType, id: &str) -> bool {
    if route_groups::is_route_group_model(id) {
        return route_groups::options().iter().any(|item| item.value == id);
    }
    !model_availability::chat_model_disabled(id)
        && model_catalog::model_capabilities_for(agent, id)
            .is_some_and(|snapshot| snapshot.capabilities.structured_output)
}

fn model(agent: AgentType, item: &Value, payload: &Value) -> Option<Value> {
    let id = item["id"].as_str()?.trim();
    if id.is_empty()
        || id.len() > MAX_ID
        || id.contains(char::is_control)
        || route_groups::is_route_group_model(id)
        || item["capabilities"]["structured_output"] != true
        || !active(agent, id)
    {
        return None;
    }
    let mut choice = option(
        id,
        item["display_name"].as_str().unwrap_or_default(),
        "model",
    );
    choice["iconUrl"] = item["icon_url"].clone();
    choice["channels"] = Value::Array(model_channels::options(payload, id));
    Some(choice)
}

async fn catalog(
    db: &AppDatabase,
    (agent, scope): (AgentType, &str),
) -> Result<Vec<Value>, PluginInvokeError> {
    ensure_scope(db, scope).await?;
    let payload = iyw_account::iyw_account_list_models_core(&db.conn, Some(agent))
        .await
        .map_err(|error| {
            tracing::warn!(code=?error.code, "[plugin-app] 获取社媒模型目录失败");
            invalid("无法获取模型和路由组，请检查原助理的登录与网络状态")
        })?;
    ensure_scope(db, scope).await?;
    let entries = payload["data"]
        .as_array()
        .ok_or_else(|| invalid("模型目录格式无效"))?;
    let mut options = entries
        .iter()
        .filter_map(|item| model(agent, item, &payload))
        .collect::<Vec<_>>();
    // 仅使用同一次账号请求下发的组，服务端漏发字段时不能沿用进程中上个账号的组。
    options.extend(
        route_groups::parse_groups(&payload)
            .into_iter()
            .map(|item| option(&item.value, &item.name, "group")),
    );
    Ok(options)
}

pub(super) async fn list(
    db: &AppDatabase,
    (instance, scope): (&Instance, &str),
) -> Result<Value, PluginInvokeError> {
    let workspace = load_workspace(db, instance.conversation_id, &instance.workspace_key)
        .await
        .map_err(|_| invalid("原会话或工作区已变化"))?;
    let options = catalog(db, (workspace.agent_type, scope)).await?;
    Ok(json!({"content":[], "structuredContent":{"options":options}}))
}

pub(crate) async fn require(
    db: &AppDatabase,
    context: (AgentType, &str),
    (model, channel): (&str, &str),
) -> Result<(), PluginInvokeError> {
    let options = catalog(db, context).await?;
    let choice = options
        .iter()
        .find(|entry| entry["value"] == model)
        .ok_or_else(|| invalid("所选模型不支持结构化输出、已停用或路由组不可用，请刷新后重选"))?;
    if !channel.is_empty()
        && !choice["channels"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|item| item["id"] == channel)
    {
        return Err(invalid("所选模型渠道不可用，请刷新并重新选择渠道"));
    }
    Ok(())
}
