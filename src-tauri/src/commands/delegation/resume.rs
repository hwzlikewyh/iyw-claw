use crate::acp::delegation::{
    broker::{DelegationBroker, StatusWait},
    types::{DelegationRequest, ResumeChild, TaskStatus},
};
use crate::acp::manager::ConnectionManager;
use crate::app_error::AppCommandError;
use crate::db::{
    service::{conversation_service, folder_service},
    AppDatabase,
};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub parent_connection_id: String,
    pub child_conversation_id: i32,
}

struct Claim {
    broker: Arc<DelegationBroker>,
    child: i32,
}

impl Claim {
    fn take(broker: &Arc<DelegationBroker>, child: i32) -> Result<Self, AppCommandError> {
        let mut running = broker.resuming.lock().unwrap_or_else(|e| e.into_inner());
        if !running.insert(child) {
            return Err(AppCommandError::invalid_input("这项委派正在恢复"));
        }
        Ok(Self {
            broker: broker.clone(),
            child,
        })
    }
}
impl Drop for Claim {
    fn drop(&mut self) {
        self.broker
            .resuming
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.child);
    }
}

pub async fn run(
    db: &AppDatabase,
    runtime: (&ConnectionManager, &Arc<DelegationBroker>),
    request: Request,
) -> Result<(), AppCommandError> {
    let (manager, broker) = runtime;
    let claim = Claim::take(broker, request.child_conversation_id)?;
    let state = manager
        .get_state(&request.parent_connection_id)
        .await
        .ok_or_else(|| AppCommandError::invalid_input("请先连接父会话"))?;
    let parent = state
        .read()
        .await
        .conversation_id
        .ok_or_else(|| AppCommandError::invalid_input("父会话尚未绑定"))?;
    let row = conversation_service::get_by_id(&db.conn, request.child_conversation_id)
        .await
        .map_err(|e| AppCommandError::database_error(e.to_string()))?;
    if row.parent_id != Some(parent)
        || row.status != "cancelled"
        || manager
            .find_connection_by_conversation_id(row.id)
            .await
            .is_some()
    {
        return Err(AppCommandError::invalid_input(
            "该委派尚在运行或不属于当前会话",
        ));
    }
    let folder = folder_service::get_folder_by_id(&db.conn, row.folder_id)
        .await
        .map_err(|e| AppCommandError::database_error(e.to_string()))?
        .ok_or_else(|| AppCommandError::invalid_input("委派目录不存在"))?;
    let Some((session_id, task_id)) = row.external_id.zip(row.delegation_call_id) else {
        return Err(AppCommandError::invalid_input("原委派缺少可恢复的会话身份"));
    };
    let report = broker
        .get_task_status(
            &request.parent_connection_id,
            Some(parent),
            &task_id,
            StatusWait::Immediate,
        )
        .await;
    if matches!(report.status, TaskStatus::Running | TaskStatus::Completed) {
        return Err(AppCommandError::invalid_input("任务状态已变化，请刷新会话"));
    }
    let resume = ResumeChild {
        conversation_id: row.id,
        folder_id: row.folder_id,
        session_id,
        task_id,
    };
    let task = DelegationRequest {
        parent_connection_id: request.parent_connection_id, parent_conversation_id: parent,
        parent_tool_use_id: row.parent_tool_use_id.ok_or_else(|| AppCommandError::invalid_input("缺少原委派记录"))?,
        agent_type: row.agent_type, task: "Resume the interrupted assignment in this session. Check the existing progress, avoid repeating completed actions, and finish the remaining work.".into(),
        working_dir: Some(folder.path), requested_working_dir: None, external_handle: None,
    };
    let result = tokio::spawn(async move {
        let report = claim.broker.start_or_resume(task, Some(resume)).await;
        drop(claim);
        report
    })
    .await
    .map_err(|e| AppCommandError::task_execution_failed(e.to_string()))?;
    if matches!(result.status, TaskStatus::Running | TaskStatus::Completed) {
        Ok(())
    } else {
        Err(AppCommandError::task_execution_failed(
            result.message.unwrap_or_else(|| "无法恢复委派".into()),
        ))
    }
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn resume_delegation(
    request: Request,
    db: tauri::State<'_, AppDatabase>,
    manager: tauri::State<'_, ConnectionManager>,
    broker: tauri::State<'_, Arc<DelegationBroker>>,
) -> Result<(), AppCommandError> {
    run(&db, (&manager, &broker), request).await
}
