use super::social_job::Job;
use super::social_policy::{signature, Settings, INVALID};
use super::{automation_service, AutomationEngine, AutomationInfo};
use crate::commands::automation::{
    automation_create_core, automation_delete_core, automation_set_enabled_core,
    automation_update_core,
};
use crate::db::entities::plugin_app_instance::Model as Instance;
use crate::models::automation::TriggerKind;
use crate::models::{AgentType, AutomationDraft, IsolationMode};
use crate::plugin_runtime::{policy, registry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use tokio::sync::Mutex;

pub(super) const KEY: &str = "social_collection";
const CHANGED: &str = "定时任务已变化，请刷新后重试";
static SAVE_LOCK: Mutex<()> = Mutex::const_new(());

// 只保存宿主授权快照与采集参数摘要，原始关键词、评论和参考资料由插件保管。
#[derive(Serialize, Deserialize)]
pub(super) struct Binding {
    pub slug: String,
    pub version: String,
    pub owner: String,
    pub permission: String,
    pub workspace: String,
    pub directory: PathBuf,
    pub task: String,
    pub mode: String,
    pub query: String,
    pub revision: String,
    pub model: String,
    #[serde(default, rename = "modelChannel")]
    pub model_channel: String,
    pub slots: Vec<String>,
    pub agent: String,
}

pub(super) fn fingerprint(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}

fn binding(
    settings: &Settings,
    (instance, scope): (&Instance, &str),
    (agent, directory): (AgentType, PathBuf),
) -> Result<Binding, &'static str> {
    let snapshot = registry::global_snapshot().ok_or(CHANGED)?;
    let plugin = snapshot.plugins.get(&instance.plugin_slug).ok_or(CHANGED)?;
    Ok(Binding {
        slug: instance.plugin_slug.clone(),
        version: instance.plugin_version.clone(),
        workspace: instance.workspace_key.clone(),
        directory,
        owner: fingerprint(scope),
        permission: policy::scope_revision(plugin, &instance.workspace_key),
        mode: settings.mode.clone(),
        task: settings.task.clone(),
        query: signature(&settings.recipe),
        revision: uuid::Uuid::new_v4().to_string(),
        model: settings.model.clone(),
        model_channel: settings.model_channel.clone(),
        agent: agent.as_wire().into_owned(),
        slots: Vec::new(),
    })
}

pub(super) fn plan(info: &AutomationInfo) -> Value {
    let binding = &info.config[KEY];
    json!({ "task":binding["task"], "id":info.id, "mode":binding["mode"], "cron":info.cron,
        "revision":binding["revision"], "timezone":info.timezone, "enabled":info.enabled,
        "slots":binding["slots"], "model":binding["model"], "agent":info.agent_type,
        "modelChannel":binding["modelChannel"].as_str().unwrap_or_default(),
        "next":info.next_run_at, "last":info.last_run_at, "status":info.last_run_status })
}

fn draft(settings: &Settings, mut binding: Binding) -> Result<AutomationDraft, &'static str> {
    let mut slots = settings.schedules()?.into_iter();
    let cron = slots.next().ok_or(INVALID)?;
    binding.slots = slots.collect();
    Ok(AutomationDraft {
        name: format!("社媒线索 · {}", settings.title),
        enabled: true,
        trigger_kind: TriggerKind::Schedule,
        cron: Some(cron),
        timezone: settings.timezone.clone(),
        agent_type: binding.agent.clone(),
        root_folder_id: None,
        isolation: IsolationMode::SharedInRoot,
        branch: None,
        is_remote_branch: false,
        config: json!({(KEY):binding, "display_text": settings.description(), "prompt_blocks": [],
            "label_snapshot": {"agent_label":"社媒线索", "folder_label":"插件采集任务"}}),
    })
}

fn owned(info: &AutomationInfo, instance: &Instance, scope: &str) -> bool {
    let binding = &info.config[KEY];
    binding["owner"] == fingerprint(scope) && binding["slug"] == instance.plugin_slug
}

impl AutomationEngine {
    async fn run_collection_once(
        &self,
        (instance, scope): (&Instance, &str),
        workspace: (AgentType, PathBuf),
        params: &Value,
    ) -> Result<Value, String> {
        let settings: Settings = serde_json::from_value(params.clone()).map_err(|_| INVALID)?;
        if settings.mode != "once" {
            return Err(INVALID.into());
        }
        settings.verify(&self.db, (workspace.0, scope)).await?;
        let auth = binding(&settings, (instance, scope), workspace)?;
        self.run_manual(Job::manual(auth)?).await
    }

    pub(crate) async fn configure_collection(
        &self,
        (instance, scope): (&Instance, &str),
        workspace: (AgentType, PathBuf),
        request: Value,
    ) -> Result<Value, String> {
        let operation = request["operation"].as_str().ok_or(INVALID)?;
        let params = &request["settings"];
        if operation == "run" {
            return self
                .run_collection_once((instance, scope), workspace, params)
                .await;
        }
        let _guard = SAVE_LOCK.lock().await;
        let rows = automation_service::list(&self.db.conn)
            .await
            .map_err(|_| CHANGED)?;
        let mut own = rows.iter().filter(|row| owned(row, instance, scope));
        if operation == "list" {
            return Ok(json!({"plans":own.map(plan).collect::<Vec<_>>(),
                "maxConcurrency":super::social_batch::MAX_PARALLEL}));
        }
        let current = own.find(|row| row.config[KEY]["task"] == params["task"]);
        if let Some(row) = current {
            if params["id"] != row.id || params["revision"] != row.config[KEY]["revision"] {
                return Err(CHANGED.into());
            }
            if matches!(operation, "pause" | "remove") {
                return self.stop_collection(row, operation).await;
            }
        }
        if operation != "save" || current.is_some_and(|row| row.enabled) {
            return Err(CHANGED.into());
        }
        let settings: Settings = serde_json::from_value(params.clone()).map_err(|_| INVALID)?;
        if current.map(|row| row.id) != settings.id
            || settings.revision.is_some() != current.is_some()
            || settings.mode == "once"
        {
            return Err(CHANGED.into());
        }
        settings.verify(&self.db, (workspace.0, scope)).await?;
        let auth = binding(&settings, (instance, scope), workspace)?;
        self.save_collection(current, draft(&settings, auth)?)
            .await
            .map_err(String::from)
    }

    async fn stop_collection(
        &self,
        current: &AutomationInfo,
        operation: &str,
    ) -> Result<Value, String> {
        if operation == "remove" {
            if current.enabled
                || automation_service::has_active_run(&self.db.conn, current.id)
                    .await
                    .map_err(|_| CHANGED)?
            {
                return Err("请先暂停并等本次运行结束".into());
            }
            automation_delete_core(&self.emitter, &self.db, current.id)
                .await
                .map_err(|_| CHANGED)?;
            return Ok(json!({"removed":current.id}));
        }
        let info = automation_set_enabled_core(&self.emitter, &self.db, current.id, false)
            .await
            .map_err(|_| CHANGED)?;
        Ok(plan(&info))
    }

    async fn save_collection(
        &self,
        current: Option<&AutomationInfo>,
        mut payload: AutomationDraft,
    ) -> Result<Value, &'static str> {
        let info = if let Some(old) = current {
            payload.root_folder_id = old.root_folder_id;
            payload.config["notification_channel_id"] =
                old.config["notification_channel_id"].clone();
            automation_update_core(&self.emitter, &self.db, &self.data_dir, old.id, payload).await
        } else {
            automation_create_core(&self.emitter, &self.db, &self.data_dir, payload).await
        }
        .map_err(|_| "原助理未能保存计划，请检查定时任务列表")?;
        let saved = automation_service::get(&self.db.conn, info.id)
            .await
            .map_err(|_| CHANGED)?;
        if saved.config[KEY] != info.config[KEY] || !saved.enabled {
            return Err(CHANGED);
        }
        tracing::info!(id = saved.id, "[automation] 插件定时采集计划已核验");
        Ok(plan(&saved))
    }
}
