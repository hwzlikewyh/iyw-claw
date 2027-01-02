use super::social_job::{Job, Outcome, STOPPED};
use super::social_schedule::{fingerprint, Binding};
use super::{automation_service, AutomationEngine, AutomationInfo, AutomationRunStatus};
use crate::commands::{plugin_apps::plugin_app_social, skill_inventory};
use crate::models::AutomationRunInfo;
use crate::plugin_runtime::{policy, recovery, registry};
use serde_json::{json, Value};
use std::path::Path;

const DENIED: &str = "社媒插件、账号、版本或授权已变化，请从插件重新确认定时采集";
impl Binding {
    pub(super) fn validate(&self, scope: &str) -> Result<(), String> {
        let snapshot = registry::global_snapshot().ok_or(DENIED)?;
        let plugin = snapshot.plugins.get(&self.slug).ok_or(DENIED)?;
        let pointer = recovery::read_pointer(Path::new(&plugin.install_root)).ok_or(DENIED)?;
        if !plugin_app_social::approved_slug(&self.slug)
            || !plugin.available
            || plugin.publisher_id != "fusion:official"
            || pointer.account_scope != scope
            || plugin.version != self.version
            || pointer.version != self.version
            || fingerprint(scope) != self.owner
        {
            return Err(DENIED.into());
        }
        self.validate_workspace(plugin)
    }

    fn validate_workspace(&self, plugin: &registry::PluginDescriptor) -> Result<(), String> {
        if !self.directory.is_dir()
            || self.workspace != skill_inventory::workspace_key(self.directory.to_str())
            || !policy::permission_granted(plugin, &self.workspace)
            || self.permission != policy::scope_revision(plugin, &self.workspace)
        {
            return Err(DENIED.into());
        }
        Ok(())
    }
}

impl AutomationEngine {
    pub(super) async fn collect_one_page(
        &self,
        input: Value,
        scope: &str,
    ) -> Result<Value, String> {
        let client = self
            .manager
            .builtin_mcp_snapshot()
            .filter(|service| service.is_ready())
            .ok_or("社媒网关尚未就绪")?;
        let mut page = client
            .read_social_page(input, scope)
            .await
            .map_err(|(message, _)| message)?;
        Ok(page["structuredContent"].take())
    }

    async fn run_bound_task(&self, task: &AutomationInfo, run_id: i32) -> Result<Outcome, String> {
        let job = Job::scheduled(task, run_id)?;
        let state = job.begin(self).await?;
        if job.binding.mode == "remind" {
            return Ok(Outcome {
                summary: "已在社媒线索标记待查询，未调用平台。请打开插件确认本次查询。".into(),
                partial: false,
            });
        }
        job.execute(self, state).await
    }

    pub(super) async fn run_manual(&self, job: Job) -> Result<Value, String> {
        let engine = super::engine().ok_or(DENIED)?;
        let guard = self
            .manager
            .acquire_operation_read()
            .await
            .map_err(|_| DENIED)?;
        let state = job.begin(self).await?;
        let result = json!({"ticket":job.ticket});
        tokio::spawn(async move {
            let _guard = guard;
            match job.execute(&engine, state).await {
                Ok(outcome) => {
                    tracing::info!(partial = outcome.partial, "[plugin-app] 手动采集已结算")
                }
                Err(error) if error == STOPPED => tracing::info!("[plugin-app] 手动采集已停止"),
                Err(_) => tracing::warn!("[plugin-app] 手动采集未完成，请核对插件运行记录"),
            }
        });
        Ok(result)
    }

    // 运行记录已落库，立即释放触发锁。后续触发由引擎看到 running 并跳过，避免排队重复计费。
    pub(super) fn start_collection(
        task: AutomationInfo,
        run: &AutomationRunInfo,
        operation: tokio::sync::OwnedRwLockReadGuard<()>,
    ) -> Result<(), String> {
        let engine = super::engine().ok_or(DENIED)?;
        let run = run.clone();
        tokio::spawn(async move {
            let _operation = operation;
            engine.run_collection(&task, &run).await;
        });
        Ok(())
    }

    async fn run_collection(&self, task: &AutomationInfo, run: &AutomationRunInfo) {
        tracing::info!(
            id = task.id,
            run_id = run.id,
            "[automation] 执行插件采集计划"
        );
        let result = self.run_bound_task(task, run.id).await;
        let (status, reason, error, summary, label) = match result {
            Ok(Outcome { summary, partial }) => {
                let reason = if partial { "partial" } else { "completed" };
                let label = if partial { "partial" } else { "succeeded" };
                tracing::info!(
                    id = task.id,
                    run_id = run.id,
                    partial,
                    "[automation] 插件采集已结算"
                );
                (
                    AutomationRunStatus::Succeeded,
                    Some(reason.into()),
                    None,
                    Some(summary),
                    label,
                )
            }
            Err(error) if error == STOPPED => (
                AutomationRunStatus::Cancelled,
                Some("stopped".into()),
                None,
                Some(error),
                "cancelled",
            ),
            Err(error) => {
                tracing::warn!(id = task.id, run_id = run.id, "[automation] 插件采集未完成");
                (
                    AutomationRunStatus::Failed,
                    None,
                    Some(error),
                    None,
                    "failed",
                )
            }
        };
        let settled =
            automation_service::settle_run(&self.db.conn, run.id, status, reason, error, summary)
                .await;
        match settled {
            Ok(true) => self.emit_settled(run, label),
            Ok(false) => {}
            Err(error) => {
                tracing::error!(run_id=run.id, %error, "[automation] 插件运行记录结算失败")
            }
        }
    }
}
