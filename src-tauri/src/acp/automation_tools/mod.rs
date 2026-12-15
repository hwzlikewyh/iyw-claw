mod bot_management;
mod bots;
mod helpers;
mod types;

pub const LIST_SCHEDULED_TASK_PROJECTS_TOOL: &str = "list_scheduled_task_projects";
pub const REQUIRED_SCHEDULED_TASK_TOOLS: [&str; 9] = [
    "list_bot_profiles",
    "create_bot_profile",
    "create_bot_group",
    "manage_bot_groups",
    LIST_SCHEDULED_TASK_PROJECTS_TOOL,
    "list_scheduled_tasks",
    "create_scheduled_task",
    "update_scheduled_task",
    "delete_scheduled_task",
];

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::commands::automation::{
    automation_create_core, automation_delete_core, automation_get_core, automation_list_core,
    automation_update_core,
};
use crate::db::entities::automation::TriggerKind;
use crate::db::entities::folder::FolderKind;
use crate::db::service::folder_service;
use crate::db::AppDatabase;
use crate::models::{AutomationInfo, FolderDetail};
use crate::web::event_bridge::EventEmitter;

use helpers::*;

use types::{
    CreateInput, DeleteInput, ListInput, ListProjectsInput, ScheduledTaskProjectView, UpdateInput,
};
pub use types::{ScheduledTaskOperation, ScheduledTaskRequest};

pub struct AutomationAgentService {
    db: Arc<AppDatabase>,
    emitter: EventEmitter,
    data_dir: PathBuf,
}

impl AutomationAgentService {
    pub(super) fn emitter(&self) -> EventEmitter {
        self.emitter.clone()
    }

    pub fn new(db: Arc<AppDatabase>, emitter: EventEmitter, data_dir: PathBuf) -> Self {
        Self {
            db,
            emitter,
            data_dir,
        }
    }

    pub async fn execute(
        &self,
        request: ScheduledTaskRequest,
        session: (bool, Option<i32>),
    ) -> Result<Value, String> {
        let request_id = uuid::Uuid::new_v4();
        let started_at = Instant::now();
        let operation = request.operation;
        tracing::info!(
            request_id = %request_id,
            operation = ?operation,
            caller_agent_type = ?request.caller_agent_type,
            "[automation-tool] request received"
        );
        let result = self.dispatch(request, session).await;
        let elapsed_ms = started_at.elapsed().as_millis();
        match &result {
            Ok(_) => tracing::info!(
                request_id = %request_id,
                operation = ?operation,
                elapsed_ms,
                "[automation-tool] request completed"
            ),
            Err(error) => tracing::warn!(
                request_id = %request_id,
                operation = ?operation,
                elapsed_ms,
                error = %error,
                "[automation-tool] request failed"
            ),
        }
        result
    }

    async fn dispatch(
        &self,
        request: ScheduledTaskRequest,
        session: (bool, Option<i32>),
    ) -> Result<Value, String> {
        let (has_session, current_conversation) = session;
        match request.operation {
            ScheduledTaskOperation::ListBots => bots::list(&self.db, request.input).await,
            ScheduledTaskOperation::CreateBot => bots::create(&self.db, request.input).await,
            ScheduledTaskOperation::CreateBotGroup => bots::group(&self.db, request.input).await,
            ScheduledTaskOperation::ManageBots if has_session => {
                bot_management::manage(&self.db, request.input, current_conversation).await
            }
            ScheduledTaskOperation::ManageBots => Err("INVALID_SESSION".into()),
            ScheduledTaskOperation::ListProjects => {
                self.list_projects(parse_empty(request.input)?).await
            }
            ScheduledTaskOperation::List => self.list(parse(request.input)?).await,
            ScheduledTaskOperation::Create => {
                self.create(parse(request.input)?, request.caller_agent_type)
                    .await
            }
            ScheduledTaskOperation::Update => self.update(parse(request.input)?, has_session).await,
            ScheduledTaskOperation::Delete => self.delete(parse(request.input)?).await,
        }
    }

    async fn list_projects(&self, _input: ListProjectsInput) -> Result<Value, String> {
        let mut projects = self
            .folders()
            .await?
            .into_iter()
            .filter(|folder| folder.kind == FolderKind::Regular)
            .map(|folder| ScheduledTaskProjectView {
                project_id: folder.id,
                name: folder.name,
            })
            .collect::<Vec<_>>();
        projects.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then(left.project_id.cmp(&right.project_id))
        });
        tracing::info!(count = projects.len(), "[automation-tool] projects listed");
        Ok(json!({ "projects": projects }))
    }

    async fn list(&self, input: ListInput) -> Result<Value, String> {
        let folders = self.folders().await?;
        let project_id =
            resolve_project_selection(&folders, input.project.as_deref(), input.project_id)?;
        let agent_type = input
            .agent_type
            .as_deref()
            .map(normalize_agent_type)
            .transpose()?;
        let rows = if let Some(id) = input.task_id {
            vec![automation_get_core(&self.db, id).await.map_err(db_error)?]
        } else {
            automation_list_core(&self.db).await.map_err(db_error)?
        };
        let tasks = rows
            .into_iter()
            .filter(|task| task.trigger_kind == TriggerKind::Schedule)
            .filter(|task| input.enabled.is_none_or(|enabled| task.enabled == enabled))
            .filter(|task| project_id.is_none_or(|id| task.root_folder_id == Some(id)))
            .filter(|task| {
                agent_type
                    .as_ref()
                    .is_none_or(|kind| &task.agent_type == kind)
            })
            .map(|task| task_view(task, &folders))
            .collect::<Vec<_>>();
        tracing::info!(
            count = tasks.len(),
            task_id = ?input.task_id,
            enabled = ?input.enabled,
            has_project_filter = input.project.is_some() || input.project_id.is_some(),
            agent_type = ?agent_type,
            "[automation-tool] list completed"
        );
        Ok(json!({ "tasks": tasks }))
    }

    async fn create(
        &self,
        input: CreateInput,
        caller_agent_type: Option<String>,
    ) -> Result<Value, String> {
        let folders = self.folders().await?;
        let folder_id =
            resolve_project_selection(&folders, input.project.as_deref(), input.project_id)?;
        let executor = if let Some(target) = &input.bot_target {
            if folder_id.is_some() || input.agent_type.is_some() {
                return Err("A Bot target already selects the workspace and agent".into());
            }
            let (_, bot, _) =
                crate::automation::bot_target::resolve(&self.db.conn, &json!(target)).await?;
            Some(bot.agent_type.as_wire().into_owned())
        } else {
            caller_agent_type
        };
        let draft = create_draft(input, executor, folder_id)?;
        let task = automation_create_core(&self.emitter, &self.db, &self.data_dir, draft)
            .await
            .map_err(db_error)?;
        let persisted = self.verify_created_task(task).await?;
        tracing::info!(
            task_id = persisted.id,
            folder_id = ?persisted.root_folder_id,
            agent_type = %persisted.agent_type,
            enabled = persisted.enabled,
            "[automation-tool] task created and verified"
        );
        let result_folders = match self.folders().await {
            Ok(result_folders) => result_folders,
            Err(error) => {
                tracing::warn!(
                    task_id = persisted.id,
                    error = %error,
                    "[automation-tool] task project metadata refresh failed"
                );
                folders
            }
        };
        Ok(json!({
            "status": "verified",
            "verified": true,
            "task": task_view(persisted, &result_folders)
        }))
    }

    async fn verify_created_task(&self, created: AutomationInfo) -> Result<AutomationInfo, String> {
        let persisted = automation_get_core(&self.db, created.id)
            .await
            .map_err(|error| verification_error(created.id, db_error(error)))?;
        verify_created_task(&created, &persisted)
            .map_err(|error| verification_error(created.id, error))?;
        Ok(persisted)
    }

    async fn update(&self, input: UpdateInput, has_session: bool) -> Result<Value, String> {
        if input.patch.is_empty() {
            return Err("patch must include at least one field".to_string());
        }
        let current = automation_get_core(&self.db, input.task_id)
            .await
            .map_err(db_error)?;
        ensure_scheduled(&current)?;
        if !has_session && current.config.get("bot_target").is_some() {
            return Err("INVALID_SESSION".into());
        }
        let folders = self.folders().await?;
        let draft = merge_patch(&folders, &current, input.patch)?;
        let task = automation_update_core(
            &self.emitter,
            &self.db,
            &self.data_dir,
            input.task_id,
            draft,
        )
        .await
        .map_err(db_error)?;
        tracing::info!(
            task_id = task.id,
            folder_id = ?task.root_folder_id,
            agent_type = %task.agent_type,
            enabled = task.enabled,
            "[automation-tool] task updated"
        );
        Ok(json!({ "task": task_view(task, &folders) }))
    }

    async fn delete(&self, input: DeleteInput) -> Result<Value, String> {
        let folders = self.folders().await?;
        let task = automation_get_core(&self.db, input.task_id)
            .await
            .map_err(db_error)?;
        ensure_scheduled(&task)?;
        let folder_id = task.root_folder_id;
        let deleted = task_view(task, &folders);
        automation_delete_core(&self.emitter, &self.db, input.task_id)
            .await
            .map_err(db_error)?;
        tracing::info!(
            task_id = input.task_id,
            folder_id = ?folder_id,
            "[automation-tool] task deleted"
        );
        Ok(json!({ "deleted": deleted }))
    }

    async fn folders(&self) -> Result<Vec<FolderDetail>, String> {
        folder_service::list_all_folder_details(&self.db.conn)
            .await
            .map_err(db_error)
    }
}

fn parse<T: DeserializeOwned>(input: Value) -> Result<T, String> {
    serde_json::from_value(input)
        .map_err(|_| "invalid input: request does not match the tool schema".to_string())
}

fn parse_empty<T: DeserializeOwned>(input: Value) -> Result<T, String> {
    parse(if input.is_null() { json!({}) } else { input })
}

fn verification_error(task_id: i32, error: impl std::fmt::Display) -> String {
    format!("task may exist but verification failed for task_id {task_id}: {error}")
}
