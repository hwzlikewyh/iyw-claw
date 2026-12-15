use super::super::connector_management::active_conversation_id;
use super::super::plugin_control_support::installed_plugin;
use super::{cancelled, command_error, invalid, success, Management};
use crate::commands::plugin_preparation::{
    self, ChangeInput, ConfigurationInput, PreparationView, ReadInput,
};
use rmcp::{model::CallToolResult, ErrorData};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const MAX_PARAMETER_BYTES: usize = 4096;

impl Management<'_> {
    pub(super) async fn prepare_plugin(
        &self,
        slug: &str,
    ) -> Result<(ChangeInput, PreparationView), ErrorData> {
        let plugin =
            installed_plugin(slug).ok_or_else(|| invalid("请核对已安装插件及其可用状态"))?;
        let conversation_id = active_conversation_id(self.handler, &self.authority).await?;
        let market_skill_id = plugin.market_skill_id.to_string();
        let request = ReadInput {
            market_skill_id: market_skill_id.clone(),
            conversation_id: Some(conversation_id),
        };
        let mut view = plugin_preparation::read(self.db(), request)
            .await
            .map_err(command_error)?;
        if view.slug != plugin.slug || view.agent_type != Some(self.authority.agent_type()) {
            return Err(invalid("当前会话或插件已变化，请刷新后重试"));
        }
        if view.schema_version < 2 {
            return Err(invalid("旧版插件请通过其连接器管理"));
        }
        let context_token = view
            .context_token
            .take()
            .ok_or_else(|| invalid("请在已保存的对话中管理插件"))?;
        let input = ChangeInput {
            market_skill_id,
            conversation_id,
            context_token,
        };
        Ok((input, view))
    }

    pub(super) async fn plugin_status(&self, slug: &str) -> Result<CallToolResult, ErrorData> {
        let (_, view) = self.prepare_plugin(slug).await?;
        Ok(success("plugin_status", summary(&view)))
    }

    pub(super) async fn check_plugin(&self, slug: &str) -> Result<CallToolResult, ErrorData> {
        let (request, view) = self.prepare_plugin(slug).await?;
        if view.state != "unchecked" || view.connectors.is_empty() {
            return Err(invalid("请先通过 plugin_status 核对配置、授权及可用连接器"));
        }
        let prompt = format!(
            "检查当前工作区插件 {} 的连接？将启动已授权的连接器并读取工具清单。",
            view.slug
        );
        if !self.confirm(prompt, "检查插件").await? {
            return Ok(cancelled("check_plugin"));
        }
        let result = plugin_preparation::check(self.db(), request)
            .await
            .map_err(command_error)?;
        Ok(success(
            "check_plugin",
            json!({"plugin_slug":view.slug, "state":result.state,"tool_count":result.tool_count}),
        ))
    }

    pub(super) async fn configure_plugin(
        &self,
        slug: &str,
        (key, values): (String, BTreeMap<String, String>),
    ) -> Result<CallToolResult, ErrorData> {
        let (request, view) = self.prepare_plugin(slug).await?;
        validate_values(&view, &key, &values)?;
        let fields = values
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("、");
        let prompt = format!(
            "更新当前工作区插件 {} 的连接器 {} 参数 {}？这将停止受影响的旧运行时。",
            view.slug, key, fields
        );
        if !self.confirm(prompt, "保存配置").await? {
            return Ok(cancelled("configure_plugin"));
        }
        let input = ConfigurationInput {
            market_skill_id: request.market_skill_id,
            conversation_id: request.conversation_id,
            context_token: request.context_token,
            connector_key: key,
            values,
            clear_keys: Vec::new(),
        };
        let emitter = self.emitter();
        let view = plugin_preparation::configuration::save(self.db(), input, emitter)
            .await
            .map_err(command_error)?;
        Ok(success("configure_plugin", summary(&view)))
    }
}

fn validate_values(
    view: &PreparationView,
    key: &str,
    values: &BTreeMap<String, String>,
) -> Result<(), ErrorData> {
    let connector = view
        .connectors
        .iter()
        .find(|item| item.key == key)
        .ok_or_else(|| invalid("未找到指定连接器"))?;
    for (name, value) in values {
        let allowed = connector
            .parameters
            .iter()
            .any(|item| item.declaration.key == *name && !item.declaration.secret);
        if !allowed
            || value.len() > MAX_PARAMETER_BYTES
            || value.trim().is_empty()
            || value.contains('\0')
        {
            return Err(invalid(
                "只允许修改插件已声明的非敏感参数，凭据请通过设置页配置",
            ));
        }
    }
    Ok(())
}

// 仅返回字段声明和是否已设置，隐藏实际值、默认值以及保存时使用的校验令牌。
pub(super) fn summary(view: &PreparationView) -> Value {
    let connectors: Vec<_> = view
        .connectors
        .iter()
        .map(|connector| {
            let fields: Vec<_> = connector
                .parameters
                .iter()
                .map(|item| {
                    let field = &item.declaration;
                    json!({"key":field.key,"label":field.label,"required":field.required,
                "secret":field.secret,"configured":item.configured})
                })
                .collect();
            json!({"connector_key":connector.key,"enabled":connector.enabled,
            "configuration_ready":connector.configuration_ready,"parameters":fields,
            "has_authentication":connector.has_authentication})
        })
        .collect();
    json!({"plugin_slug": view.slug, "version": view.installed_version, "state": view.state,
        "permission_granted": view.permission_granted, "connectors":connectors,
        "dependencies_verified":view.dependencies.verified})
}
