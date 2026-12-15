use crate::acp::types::AgentSkillScope;
use rmcp::{model::CallToolResult, ErrorData};
use sea_orm::DatabaseConnection;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::authority::SessionContext;
use super::connector_management::{cancelled, request_confirmation, success};
use super::delivery::RelayDelivery;
use super::handler::BuiltinMcpHandler;
use super::invocation::ensure_active;

mod market;
mod plugins;
mod preparation;
mod schema;
mod skills;
pub(super) use schema::tool;

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    ListSkills {
        query: Option<String>,
        offset: Option<usize>,
    },
    ListPlugins {
        query: Option<String>,
        offset: Option<usize>,
    },
    MarketSearch {
        query: Option<String>,
        page: Option<u32>,
    },
    InstallSkill {
        market_id: String,
        version: String,
    },
    ImportSkill {
        skill_id: String,
        scope: AgentSkillScope,
        directory: String,
    },
    SetSkillEnabled {
        skill_id: String,
        scope: AgentSkillScope,
        enabled: bool,
    },
    UninstallSkill {
        skill_id: String,
        scope: AgentSkillScope,
    },
    InstallPlugin {
        market_id: String,
        version: String,
        plugin_slug: String,
    },
    SetPluginEnabled {
        plugin_slug: String,
        enabled: bool,
    },
    PluginStatus {
        plugin_slug: String,
    },
    CheckPlugin {
        plugin_slug: String,
    },
    ConfigurePlugin {
        plugin_slug: String,
        connector_key: String,
        values: std::collections::BTreeMap<String, String>,
    },
    UninstallPlugin {
        market_id: String,
        plugin_slug: String,
    },
}

pub(super) struct Management<'a> {
    pub handler: &'a BuiltinMcpHandler,
    pub authority: SessionContext,
    pub delivery: Option<RelayDelivery>,
    pub request_id: Value,
    pub request_cancel: CancellationToken,
}

impl Management<'_> {
    fn db(&self) -> &DatabaseConnection {
        &self.handler.gateway_service().conn
    }

    pub(super) async fn execute(&self, args: Value) -> Result<CallToolResult, ErrorData> {
        ensure_active(&self.authority, &self.request_cancel)?;
        super::policy::require_call(&self.authority).await?;
        super::capability_schema::validate(&schema::tool()["inputSchema"], &args)
            .map_err(|_| invalid("操作或参数不符合扩展管理工具定义"))?;
        let request = serde_json::from_value::<Request>(args)
            .map_err(|_| invalid("操作或参数不符合扩展管理工具定义"))?;
        self.dispatch(request).await
    }

    fn emitter(&self) -> crate::web::event_bridge::EventEmitter {
        self.handler
            .gateway_service()
            .listener()
            .automation
            .emitter()
    }

    async fn dispatch(&self, request: Request) -> Result<CallToolResult, ErrorData> {
        match request {
            Request::ListSkills { query, offset } => self.skills(query, offset).await,
            Request::ListPlugins { query, offset } => self.plugins(query, offset),
            Request::MarketSearch { query, page } => self.search(query, page).await,
            Request::InstallSkill { market_id, version } => {
                self.install_skill(market_id, version).await
            }
            Request::ImportSkill {
                skill_id,
                scope,
                directory,
            } => self.import_skill((skill_id, scope), directory).await,
            Request::SetSkillEnabled {
                skill_id,
                scope,
                enabled,
            } => self.change_skill((skill_id, scope), Some(enabled)).await,
            Request::UninstallSkill { skill_id, scope } => {
                self.change_skill((skill_id, scope), None).await
            }
            Request::InstallPlugin {
                market_id,
                version,
                plugin_slug,
            } => self.install_plugin((market_id, version), plugin_slug).await,
            Request::SetPluginEnabled {
                plugin_slug,
                enabled,
            } => self.set_plugin(&plugin_slug, enabled).await,
            Request::PluginStatus { plugin_slug } => self.plugin_status(&plugin_slug).await,
            Request::CheckPlugin { plugin_slug } => self.check_plugin(&plugin_slug).await,
            Request::ConfigurePlugin {
                plugin_slug,
                connector_key,
                values,
            } => {
                self.configure_plugin(&plugin_slug, (connector_key, values))
                    .await
            }
            Request::UninstallPlugin {
                market_id,
                plugin_slug,
            } => self.remove_plugin(market_id, &plugin_slug).await,
        }
    }

    pub(super) async fn confirm_bot_delete(&self, args: &Value) -> Result<bool, ErrorData> {
        use crate::commands::bot_groups::{BotDeleteInput, BotDeleteTarget};
        let input: BotDeleteInput = serde_json::from_value(json!({
            "target": args["target"], "expectedName": args["expectedName"]
        }))
        .map_err(|_| invalid("请核对删除对象和名称"))?;
        let target = match input.target {
            BotDeleteTarget::Group { id } => format!("群聊（ID {id}）及其中全部话题和消息"),
            BotDeleteTarget::Topic { id, group_id } => {
                format!("群聊 {group_id} 的话题（ID {id}）及其中全部消息")
            }
            BotDeleteTarget::Profile { id } => {
                format!("Bot（ID {id}），并从所有对话移除该成员，保留旧消息署名")
            }
        };
        let prompt = format!(
            "确认删除「{}」对应的{}？已绑定的定时任务会暂停，工作区文件保留。",
            input.expected_name, target
        );
        self.confirm(prompt, "确认删除").await
    }

    pub(super) async fn confirm(
        &self,
        prompt: String,
        label: &'static str,
    ) -> Result<bool, ErrorData> {
        let approved = request_confirmation(
            self.handler,
            self.authority.clone(),
            self.delivery.clone(),
            self.request_id.clone(),
            self.request_cancel.clone(),
            prompt,
            label,
        )
        .await?;
        ensure_active(&self.authority, &self.request_cancel)?;
        if approved {
            super::policy::require_call(&self.authority).await?;
        }
        Ok(approved)
    }
}

fn invalid(message: &'static str) -> ErrorData {
    ErrorData::invalid_params(message, None)
}

fn command_error(error: crate::app_error::AppCommandError) -> ErrorData {
    ErrorData::internal_error(error.message, None)
}

const PAGE_SIZE: u32 = 25;

fn page(items: impl Iterator<Item = Value>, offset: Option<usize>) -> Value {
    let start = offset.unwrap_or_default();
    let mut items: Vec<_> = items.skip(start).take(PAGE_SIZE as usize + 1).collect();
    let next = (items.len() > PAGE_SIZE as usize).then(|| start + PAGE_SIZE as usize);
    items.truncate(PAGE_SIZE as usize);
    json!({"items":items,"next_offset":next})
}

fn matches_query(query: &Option<String>, fields: &[&str]) -> bool {
    let query = query.as_deref().unwrap_or_default().trim().to_lowercase();
    fields
        .iter()
        .any(|value| value.to_lowercase().contains(&query))
}
