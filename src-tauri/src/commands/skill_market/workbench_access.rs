use super::{
    client, parse_value, SkillAvailability, AVAILABILITY_BATCH_SIZE, AVAILABILITY_TIMEOUT,
};
use crate::app_error::AppCommandError;
use crate::commands::mcp_cli_config::account_scope;
use crate::plugin_runtime::registry::PluginDescriptor;
use sea_orm::DatabaseConnection;
use std::collections::HashSet;

// 工作台入口声明使用 v2 原有的 app key。仅新增入口要求在线复核，保留旧插件离线行为。
pub(crate) fn managed(plugin: &PluginDescriptor) -> bool {
    plugin.manifest.components.iter().any(|item| {
        item.kind == "app"
            && ["workbench-single-", "workbench-project-", "workbench-page-"]
                .iter()
                .any(|prefix| item.key.starts_with(*prefix))
    })
}

pub(crate) async fn available(
    conn: &DatabaseConnection,
    ids: &[i64],
) -> Result<HashSet<i64>, AppCommandError> {
    let mut allowed = HashSet::new();
    if ids.is_empty() {
        return Ok(allowed);
    }
    let scope = account_scope(conn).await?;
    for batch in ids.chunks(AVAILABILITY_BATCH_SIZE) {
        let body =
            serde_json::json!({"ids": batch.iter().map(ToString::to_string).collect::<Vec<_>>()});
        let builder = client::request(conn, reqwest::Method::POST, "/skills/availability")
            .await?
            .json(&body)
            .timeout(AVAILABILITY_TIMEOUT);
        let items: Vec<SkillAvailability> =
            parse_value(client::send(builder).await?, Some("items"))?;
        allowed.extend(
            items
                .into_iter()
                .filter(|row| row.status == "available")
                .filter_map(|row| row.id.parse::<i64>().ok())
                .filter(|id| batch.contains(id)),
        );
    }
    if account_scope(conn).await? != scope {
        return Err(AppCommandError::permission_denied(
            "当前账号或组织已切换，请重新打开插件",
        ));
    }
    Ok(allowed)
}

pub(crate) async fn require(
    conn: &DatabaseConnection,
    plugin: &PluginDescriptor,
) -> Result<(), AppCommandError> {
    if !managed(plugin) {
        return Ok(());
    }
    let id = plugin.market_skill_id;
    if !available(conn, &[id]).await?.contains(&id) {
        tracing::warn!(skill_id = id, "[workbench] 当前账号无权使用此插件");
        return Err(AppCommandError::permission_denied(
            "当前组织无权使用此插件，或插件已停用",
        ));
    }
    Ok(())
}

// 模型发起的调用与页面共用组织范围，身份和本地授权由现有路由继续核对。
pub(crate) async fn require_invocation(
    conn: &DatabaseConnection,
    slug: &str,
) -> Result<(), crate::plugin_runtime::types::PluginInvokeError> {
    use crate::plugin_runtime::{registry, types::PluginInvokeError};
    let snapshot = registry::global_snapshot()
        .ok_or_else(|| PluginInvokeError::before_effect("plugin_unavailable", "插件目录未就绪"))?;
    let plugin = snapshot.plugins.get(slug).ok_or_else(|| {
        PluginInvokeError::before_effect("plugin_unavailable", "插件已卸载或不可用")
    })?;
    require(conn, plugin)
        .await
        .map_err(|error| PluginInvokeError::before_effect("plugin_unauthorized", error.message))
}
