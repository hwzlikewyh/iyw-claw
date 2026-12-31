use super::plugin_app_tools::{find_instance, plugin_error};
use crate::acp::manager::ConnectionManager;
use crate::db::{entities::plugin_app_instance::Model as Instance, AppDatabase};
use crate::plugin_runtime::{recovery, registry, types::PluginInvokeError};
use serde_json::Value;
use std::path::Path;

const READ: &str = "iyw_social_read";
const SUGGEST: &str = "iyw_social_suggest";
const SOURCES: &str = "iyw_social_sources";
const MODELS: &str = "iyw_social_models";
const SCHEDULE: &str = "iyw_social_schedule";
const FIRST_PARTY_PLUGIN: &str = "iyw-social-leads";
const EDITION_PREFIX: &str = "iyw-social-leads-org-";
const EDITION_LENGTH: usize = 16;
pub(crate) const INBOX: &str = "workbench-single-window-inbox";

pub(crate) fn approved_slug(slug: &str) -> bool {
    slug == FIRST_PARTY_PLUGIN
        || slug.strip_prefix(EDITION_PREFIX).is_some_and(|suffix| {
            suffix.len() == EDITION_LENGTH && suffix.bytes().all(|v| v.is_ascii_hexdigit())
        })
}

// 宿主按当前安装和页面声明限制社媒数据源的调用方。
fn approved_scope(instance: &Instance) -> Result<String, PluginInvokeError> {
    if !approved_slug(&instance.plugin_slug) || instance.app_key != INBOX {
        return Err(plugin_error(
            "plugin_app_unauthorized",
            "此插件未获准使用社媒查询",
        ));
    }
    registry::global_snapshot()
        .and_then(|snapshot| {
            let plugin = snapshot.plugins.get(&instance.plugin_slug)?;
            if plugin.publisher_id != "fusion:official"
                || !plugin.available
                || plugin.version != instance.plugin_version
            {
                return None;
            }
            recovery::read_pointer(Path::new(&plugin.install_root))
        })
        .filter(|pointer| {
            pointer.version == instance.plugin_version && !pointer.account_scope.is_empty()
        })
        .map(|pointer| pointer.account_scope)
        .ok_or_else(|| plugin_error("plugin_app_unauthorized", "插件安装或账号已变化"))
}

async fn verify_active(
    db: &AppDatabase,
    instance_id: &str,
    instance: &Instance,
) -> Result<(), PluginInvokeError> {
    let revoked = |_| {
        PluginInvokeError::after_dispatch(
            "plugin_app_unavailable",
            "查询已发出，当前权限已变化，未返回数据",
        )
    };
    let active = find_instance(db, instance_id).await.map_err(revoked)?;
    if active.plugin_version != instance.plugin_version
        || active.workspace_key != instance.workspace_key
    {
        return Err(PluginInvokeError::after_dispatch(
            "plugin_app_unavailable",
            "查询已发出，插件已切换，未返回查询结果",
        ));
    }
    super::plugin_app_tools::authorize_app_message(db, instance_id, "tools/call")
        .await
        .map_err(revoked)
}

// 在通用租约、授权版本、组织、工作区和启用状态检查后，进一步限定受信任的调用者。
pub(super) fn handles(name: &Value) -> bool {
    matches!(
        name.as_str(),
        Some(READ | SUGGEST | SCHEDULE | MODELS | SOURCES)
    )
}

async fn schedule(
    db: &AppDatabase,
    (instance, scope): (&Instance, &str),
    params: Value,
) -> Result<Value, PluginInvokeError> {
    let workspace = super::plugin_app_context::load_workspace(
        db,
        instance.conversation_id,
        &instance.workspace_key,
    )
    .await
    .map_err(|_| plugin_error("plugin_app_invalid", "原会话已变化"))?;
    let engine = crate::automation::engine()
        .ok_or_else(|| plugin_error("plugin_app_unavailable", "原助理定时任务服务未就绪"))?;
    let result = engine
        .configure_collection(
            (instance, scope),
            (workspace.agent_type, workspace.workspace_dir),
            params,
        )
        .await
        .map_err(|message| plugin_error("plugin_schedule_failed", message))?;
    Ok(serde_json::json!({"content":[], "structuredContent":result}))
}

pub(super) async fn dispatch(
    services: (&AppDatabase, &ConnectionManager),
    instance_id: &str,
    params: Value,
) -> Result<Value, PluginInvokeError> {
    let (db, manager) = services;
    let instance = find_instance(db, instance_id).await?;
    let scope = approved_scope(&instance)?;
    super::plugin_social_models::ensure_scope(db, &scope).await?;
    let context = (&instance, scope.as_str());
    let result = match params["name"].as_str() {
        Some(MODELS) => super::plugin_social_models::list(db, context).await?,
        Some(SCHEDULE) => schedule(db, context, params["arguments"].clone()).await?,
        Some(SUGGEST) => {
            super::plugin_social_suggestions::suggest(db, context, params["arguments"].clone())
                .await?
        }
        Some(READ | SOURCES) => read_page(manager, &scope, &params).await?,
        _ => return Err(plugin_error("plugin_app_invalid", "不支持的社媒操作")),
    };
    verify_active(db, instance_id, &instance).await?;
    Ok(result)
}

async fn read_page(
    manager: &ConnectionManager,
    scope: &str,
    params: &Value,
) -> Result<Value, PluginInvokeError> {
    let client = manager
        .builtin_mcp_snapshot()
        .filter(|client| client.is_ready())
        .ok_or_else(|| plugin_error("plugin_app_unavailable", "当前账号的远程网关尚未就绪"))?;
    let input = if params["name"] == SOURCES {
        serde_json::json!({"action":"directory"})
    } else {
        params["arguments"].clone()
    };
    client
        .read_social_page(input, scope)
        .await
        .map_err(|(message, dispatched)| {
            if dispatched {
                PluginInvokeError::after_dispatch("social_read_failed", message)
            } else {
                plugin_error("social_read_failed", message)
            }
        })
}
