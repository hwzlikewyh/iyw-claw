use super::social_policy::{signature, Budget, INVALID};
use super::social_schedule::{plan, Binding, KEY};
use super::{
    automation_service, parse_agent_type, run_by_id, AgentType, AutomationEngine, AutomationInfo,
    AutomationRunStatus,
};
use crate::commands::{
    mcp_cli_config,
    plugin_apps::{plugin_app_social, plugin_social_models, plugin_social_suggestions},
    skill_market,
};
use crate::plugin_runtime::{global, types::PluginAppToolCall};
use serde_json::{json, Value};

const DENIED: &str = "社媒插件、账号或授权已变化，请重新打开插件";
pub(super) const STOPPED: &str = "任务已暂停、停止或变更，未继续执行";
const STORE_FAILED: &str = "未能合并本次结果，请同步并检查插件存储。已发出的请求可能计费";
const BACKGROUND_CONTEXT: i64 = 0;

// 仅允许已知的本地错误反馈到宿主记录，避免泄露第三方响应或插件内部数据。
fn page_error(error: String) -> String {
    let known = [
        "未找到匹配的抖音号",
        "未找到唯一同名账号",
        "无法识别该平台的数据结构",
        "未能识别指定帖子的正文",
        "返回记录缺少有效标识",
        "平台未完成本次查询",
        "评论与选中的原帖不匹配",
        "已达到 6 MB",
        "工作台最多保留 1500 条帖子",
        "任务内容与确认时不一致",
    ];
    if error.starts_with("采集已停止") {
        return STOPPED.to_string();
    }
    if known.iter().any(|prefix| error.starts_with(*prefix)) {
        return error;
    }
    STORE_FAILED.to_string()
}

pub(super) struct Job {
    pub binding: Binding,
    agent: AgentType,
    plan: Value,
    pub ticket: String,
    scheduled: Option<(AutomationInfo, i32)>,
}

impl Job {
    pub fn manual(binding: Binding) -> Result<Self, String> {
        let agent = parse_agent_type(&binding.agent)?;
        let plan = json!({"mode":"once", "model":binding.model});
        Ok(Self {
            agent,
            plan,
            ticket: binding.revision.clone(),
            binding,
            scheduled: None,
        })
    }

    pub fn scheduled(task: &AutomationInfo, run: i32) -> Result<Self, String> {
        let binding: Binding =
            serde_json::from_value(task.config[KEY].clone()).map_err(|_| INVALID)?;
        if !matches!(binding.mode.as_str(), "collect" | "remind")
            || task.agent_type != binding.agent
        {
            return Err(INVALID.into());
        }
        Ok(Self {
            agent: parse_agent_type(&binding.agent)?,
            plan: plan(task),
            binding,
            ticket: uuid::Uuid::new_v4().to_string(),
            scheduled: Some((task.clone(), run)),
        })
    }

    async fn scope(&self, engine: &AutomationEngine) -> Result<String, String> {
        let scope = mcp_cli_config::account_scope(&engine.db.conn)
            .await
            .map_err(|_| DENIED)?;
        self.binding.validate(&scope)?;
        skill_market::workbench_access::require_invocation(&engine.db.conn, &self.binding.slug)
            .await
            .map_err(|_| DENIED)?;
        Ok(scope)
    }

    async fn verify(&self, engine: &AutomationEngine) -> Result<String, String> {
        let scope = self.scope(engine).await?;
        let Some((task, run)) = &self.scheduled else {
            return Ok(scope);
        };
        let active = run_by_id(&engine.db.conn, *run)
            .await
            .map_err(|_| STOPPED)?
            .ok_or(STOPPED)?;
        let latest = automation_service::get(&engine.db.conn, task.id)
            .await
            .map_err(|_| STOPPED)?;
        if !latest.enabled
            || active.status != AutomationRunStatus::Running
            || latest.config[KEY] != task.config[KEY]
            || latest.cron != task.cron
            || latest.timezone != task.timezone
            || latest.agent_type != task.agent_type
        {
            return Err(STOPPED.into());
        }
        Ok(scope)
    }

    async fn call(&self, operation: &str, page: Value) -> Result<Value, String> {
        let binding = &self.binding;
        let mut args = json!({"task":binding.task, "operation":operation, "plan":self.plan,
            "ticket":self.ticket, "page":page});
        let call = PluginAppToolCall {
            conversation_id: BACKGROUND_CONTEXT,
            plugin_slug: binding.slug.clone(),
            plugin_version: binding.version.clone(),
            app_key: plugin_app_social::INBOX.to_string(),
            tool_name: "scheduled_lead_page".into(),
            arguments: args.as_object_mut().map(std::mem::take).ok_or(INVALID)?,
            workspace_key: binding.workspace.clone(),
            workspace_dir: binding.directory.clone(),
            agent_type: self.agent,
        };
        let result = global::router()
            .ok_or(DENIED)?
            .invoke_app_tool(call)
            .await
            .map_err(|_| DENIED)?;
        if result.is_error == Some(true) {
            let message = result.content.iter().find_map(|part| part.as_text());
            return Err(message
                .map(|part| part.text.clone())
                .unwrap_or_else(|| INVALID.into()));
        }
        result.structured_content.ok_or_else(|| INVALID.into())
    }

    pub async fn begin(&self, engine: &AutomationEngine) -> Result<Value, String> {
        let scope = self.verify(engine).await?;
        let state = self.call("inspect", json!({})).await?;
        if signature(&state["recipe"]) != self.binding.query {
            return Err(INVALID.into());
        }
        Budget::new(&state["recipe"])?;
        if self.scheduled.is_some() && !self.binding.model.is_empty() {
            plugin_social_models::require(&engine.db, (self.agent, &scope), &self.binding.model)
                .await
                .map_err(|error| error.message)?;
        }
        self.verify(engine).await?;
        let mode = if self.binding.mode == "remind" {
            "remind"
        } else {
            "begin"
        };
        let step = self.call(mode, json!({"recipe":state["recipe"]})).await?;
        Ok(json!({"recipe": state["recipe"], "step":step}))
    }

    async fn dispatch(
        &self,
        (engine, budget): (&AutomationEngine, &mut Budget),
        (recipe, step): (&Value, &Value),
    ) -> Result<Value, String> {
        let scope = self.verify(engine).await?;
        let active = self.call("inspect", json!({})).await?;
        if active["ticket"] != self.ticket || active["recipe"] != *recipe {
            return Err(STOPPED.into());
        }
        let mut input = step["input"].clone();
        match step["kind"].as_str() {
            Some("read") => {
                budget.allow_read(recipe, &input)?;
                engine.collect_one_page(input, &scope).await
            }
            Some("ai") => {
                budget.allow_model((&self.binding, recipe), &mut input)?;
                let response =
                    plugin_social_suggestions::analyze(&engine.db, (self.agent, &scope), input)
                        .await
                        .map_err(|err| err.message)?;
                Ok(response["structuredContent"].clone())
            }
            _ => Err(INVALID.into()),
        }
    }

    async fn pages(&self, engine: &AutomationEngine, mut state: Value) -> Result<String, String> {
        let recipe = state["recipe"].take();
        let mut step = state["step"].take();
        let mut budget = Budget::new(&recipe)?;
        while step["kind"] != "done" {
            let page = self
                .dispatch((engine, &mut budget), (&recipe, &step))
                .await?;
            self.verify(engine).await?;
            step = self
                .call(
                    "step",
                    json!({"recipe":recipe,"cursor":step["cursor"],"result":page}),
                )
                .await
                .map_err(page_error)?;
        }
        let summary = step["summary"].as_str().ok_or(INVALID)?;
        if step["partial"] == true {
            return Err(summary.into());
        }
        Ok(summary.into())
    }

    pub async fn execute(&self, engine: &AutomationEngine, state: Value) -> Result<String, String> {
        let result = self.pages(engine, state).await;
        if let Err(error) = &result {
            if self.scope(engine).await.is_ok() {
                let _ = self
                    .call(
                        "finish",
                        json!({"reason":error,"cancelled":error == STOPPED}),
                    )
                    .await;
            }
        }
        result
    }
}
