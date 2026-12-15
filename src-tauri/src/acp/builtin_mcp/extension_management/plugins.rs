use super::super::plugin_control::{PluginControlRequest, PluginInstallRequest};
use super::super::plugin_control_support::permission_summary;
use super::{cancelled, command_error, invalid, matches_query, page, success, Management};
use crate::commands::{plugin_preparation, skill_market::plugin_remove};
use crate::plugin_runtime::{policy, registry};
use rmcp::{model::CallToolResult, ErrorData};
use serde_json::{json, Value};
use std::collections::BTreeSet;

impl Management<'_> {
    pub(super) fn plugins(
        &self,
        query: Option<String>,
        offset: Option<usize>,
    ) -> Result<CallToolResult, ErrorData> {
        let snapshot = registry::global_snapshot().ok_or_else(|| invalid("插件注册表暂不可用"))?;
        let items = snapshot
            .plugins
            .values()
            .filter(|plugin| {
                matches_query(&query, &[&plugin.slug, &plugin.market_skill_id.to_string()])
            })
            .map(|plugin| self.plugin_view(plugin));
        Ok(success("list_plugins", page(items, offset)))
    }

    fn plugin_view(&self, plugin: &registry::PluginDescriptor) -> Value {
        let workspace = crate::commands::skill_inventory::workspace_key(Some(
            self.authority.cwd().to_string_lossy().as_ref(),
        ));
        let agent = self.authority.agent_type().as_wire();
        let connectors: BTreeSet<_> = plugin
            .manifest
            .components
            .iter()
            .filter(|item| item.kind == "connector")
            .map(|item| item.key.as_str())
            .collect();
        let enabled = connectors
            .iter()
            .filter(|key| policy::activation_enabled(plugin, (key, &workspace, agent.as_ref())))
            .count();
        json!({
            "market_id":plugin.market_skill_id.to_string(),"plugin_slug":plugin.slug,
            "version":plugin.version,"available":plugin.available,"state":plugin.reconcile_state,
            "enabled_connectors":enabled,"connector_count":connectors.len(),
            "permission_granted":policy::permission_granted(plugin,&workspace)
        })
    }

    pub(super) async fn install_plugin(
        &self,
        (skill_id, version): (String, String),
        plugin_name: String,
    ) -> Result<CallToolResult, ErrorData> {
        let request = PluginInstallRequest {
            skill_id,
            version,
            plugin_name,
        };
        self.handler
            .control_plugin(
                self.authority.clone(),
                self.delivery.clone(),
                PluginControlRequest::Install(request),
                self.request_id.clone(),
                self.request_cancel.clone(),
            )
            .await
    }

    pub(super) async fn set_plugin(
        &self,
        slug: &str,
        enabled: bool,
    ) -> Result<CallToolResult, ErrorData> {
        let (input, view) = self.prepare_plugin(slug).await?;
        let label = if enabled {
            "启用插件"
        } else {
            "停用插件"
        };
        let mut prompt = format!(
            "为当前工作区和智能体{} {}（版本 {}）？",
            label, view.slug, view.installed_version
        );
        if enabled {
            let permissions = view
                .permissions
                .as_ref()
                .ok_or_else(|| invalid("缺少插件权限声明"))?;
            prompt.push(' ');
            prompt.push_str(&permission_summary(permissions));
        }
        if !self.confirm(prompt, label).await? {
            return Ok(cancelled("set_plugin_enabled"));
        }
        let emitter = self.emitter();
        let view = plugin_preparation::change(self.db(), input, (enabled, emitter))
            .await
            .map_err(command_error)?;
        Ok(success(
            "set_plugin_enabled",
            super::preparation::summary(&view),
        ))
    }

    pub(super) async fn remove_plugin(
        &self,
        id: String,
        slug: &str,
    ) -> Result<CallToolResult, ErrorData> {
        let input = plugin_remove::InspectInput {
            market_skill_id: id.clone(),
        };
        let review = plugin_remove::inspect(self.db(), input)
            .await
            .map_err(command_error)?;
        if review.id != id || review.slug != slug {
            return Err(invalid("插件 ID 与名称不一致，请刷新后重试"));
        }
        let Some(token) = review.review_token else {
            return Ok(CallToolResult::structured_error(json!({
                "state":review.state,"plugin_slug":slug,"success":false
            })));
        };
        let affected = review
            .affected
            .iter()
            .map(|entry| entry.slug.as_str())
            .collect::<Vec<_>>();
        let question = format!(
            "从本机卸载插件 {}（版本 {}，ID {}）？将停止相关运行并移除 {}。保留账号数据和 {} 个共享或其他依赖。{}",
            slug, review.version, id, affected.join("、"), review.retained.len(), review.warnings.join(" ")
        );
        if !self.confirm(question, "卸载插件").await? {
            return Ok(cancelled("uninstall_plugin"));
        }
        let input = plugin_remove::ApplyInput {
            market_skill_id: id,
            review_token: token,
            clear_account_data: false,
        };
        let emitter = self.emitter();
        let result = plugin_remove::apply(self.db(), input, emitter)
            .await
            .map_err(command_error)?;
        Ok(success(
            "uninstall_plugin",
            json!({
                "market_id":result.id,"plugin_slug":result.slug,"state":result.state,
                "affected":result.affected,"retained":result.retained,"account_data_cleared":false
            }),
        ))
    }
}
