use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use sea_orm::DatabaseConnection;
use tokio::sync::Notify;
use tokio::task::JoinSet;

use crate::acp::manager::ConnectionManager;
use crate::app_error::AppCommandError;
use crate::db::entities::bot_group::run_step;
use crate::db::service::bot_group_service::{self as groups, StartRunInput};
use crate::db::AppDatabase;
use crate::web::event_bridge::{emit_event, EventEmitter};

use super::{BotGroupRunInfo, BotGroupRunStartInput};

const RECONCILE_INTERVAL: Duration = Duration::from_secs(30);
const GROUP_CHANGED: &str = "bot-groups://changed";
static HOST: OnceLock<BotHost> = OnceLock::new();

pub(super) struct BotHost {
    pub db: AppDatabase,
    pub manager: ConnectionManager,
    pub emitter: EventEmitter,
    pub data_dir: PathBuf,
    wake: Notify,
}

fn host() -> Result<&'static BotHost, AppCommandError> {
    HOST.get().ok_or_else(|| {
        AppCommandError::task_execution_failed(
            "群聊运行服务未就绪，请在持有当前数据库的工作区内重试",
        )
    })
}

pub(super) fn changed() {
    if let Some(host) = HOST.get() {
        emit_event(&host.emitter, GROUP_CHANGED, ());
    }
}

pub(super) fn catalog_changed() {
    if let Some(host) = HOST.get() {
        emit_event(&host.emitter, "bot-groups://catalog", ());
    }
}

pub(super) fn items_deleted(paused: Vec<i32>) {
    if let Some(host) = HOST.get() {
        use crate::web::event_bridge::{AutomationChange, AUTOMATION_CHANGED_EVENT};
        for id in paused {
            emit_event(
                &host.emitter,
                AUTOMATION_CHANGED_EVENT,
                AutomationChange::Upsert { id },
            );
        }
        #[cfg(feature = "tauri-runtime")]
        crate::automation::keep_awake::notify_changed();
    }
    catalog_changed();
    changed();
}

// 两种启动入口都在取得同一数据库的独占执行锁之后启动。客户端刷新不会重建工作任务。
pub async fn run_worker(
    conn: DatabaseConnection,
    manager: ConnectionManager,
    (emitter, data_dir): (EventEmitter, PathBuf),
) {
    let host = BotHost {
        db: AppDatabase { conn },
        manager,
        emitter,
        data_dir,
        wake: Notify::new(),
    };
    if HOST.set(host).is_err() {
        return;
    }
    let Some(host) = HOST.get() else { return };
    let mut jobs = JoinSet::new();
    let mut active = HashSet::new();
    loop {
        if let Err(error) = host.schedule(&mut jobs, &mut active).await {
            tracing::error!(%error, "[bot-groups] Failed to read pending steps");
        }
        tokio::select! {
            _ = host.wake.notified() => {}
            _ = tokio::time::sleep(RECONCILE_INTERVAL) => {}
            result = jobs.join_next(), if !jobs.is_empty() => {
                match result {
                    Some(Ok(id)) => { active.remove(&id); }
                    Some(Err(error)) => tracing::error!(%error, "[bot-groups] Delivery task stopped"),
                    None => {}
                }
            }
        }
    }
}

impl BotHost {
    async fn schedule(
        &'static self,
        jobs: &mut JoinSet<i32>,
        active: &mut HashSet<i32>,
    ) -> Result<(), crate::db::error::DbError> {
        let steps = groups::pending_steps(&self.db.conn).await?;
        for step in steps {
            if !active.insert(step.id) {
                continue;
            }
            jobs.spawn(async move {
                let id = step.id;
                self.process(step).await;
                id
            });
        }
        Ok(())
    }

    async fn process(&self, step: run_step::Model) {
        use futures::FutureExt;
        let outcome = std::panic::AssertUnwindSafe(self.deliver_or_recover(&step))
            .catch_unwind()
            .await
            .unwrap_or_else(|_| Err("Bot delivery interrupted".into()));
        if let Err(error) = outcome {
            tracing::warn!(run_id=step.run_id, step_id=step.id, %error, "[bot-groups] Delivery failed");
            if let Err(error) = groups::fail_step(&self.db.conn, step.run_id, step.id, error).await
            {
                tracing::error!(step_id=step.id, %error, "[bot-groups] Could not settle failed delivery");
            }
        }
        crate::automation::engine::BOT_RUN_CHANGED.notify_one();
        changed();
    }

    pub(super) async fn disconnect(&self, id: &str) {
        if self.manager.get_state(id).await.is_some() {
            if let Err(error) = self
                .manager
                .disconnect_with_source(id, "bot_group_settled")
                .await
            {
                tracing::warn!(%error, "[bot-groups] Member connection cleanup failed");
            }
        }
    }
}

pub async fn bot_group_start_run_core(
    db: &AppDatabase,
    input: BotGroupRunStartInput,
) -> Result<BotGroupRunInfo, AppCommandError> {
    start_targeted(db, input, None).await
}

pub(crate) async fn start_targeted(
    db: &AppDatabase,
    input: BotGroupRunStartInput,
    scheduled_bot: Option<(i32, i32)>,
) -> Result<BotGroupRunInfo, AppCommandError> {
    let host = host()?;
    let (run, _) = groups::start_run(
        &db.conn,
        StartRunInput {
            scheduled_bot,
            rounds: input.rounds,
            replay_from: input.replay_from,
            conversation_id: input.conversation_id,
            expected_recipients: input.preferences.iter().map(|item| item.bot_id).collect(),
            request_json: super::request::encode(input.preferences, input.attachments)?,
            topic_id: input.topic_id,
            content: input.content,
            client_message_id: input.client_message_id,
        },
    )
    .await?;
    tracing::info!(
        run_id = run.id,
        topic_id = run.topic_id,
        steps = run.steps.len(),
        "[bot-groups] Message accepted"
    );
    host.wake.notify_one();
    catalog_changed();
    changed();
    Ok(run)
}

pub async fn bot_group_get_active_runs_core(
    db: &AppDatabase,
    topic_id: i32,
) -> Result<Vec<BotGroupRunInfo>, AppCommandError> {
    Ok(groups::get_active_runs(&db.conn, topic_id).await?)
}

pub async fn bot_group_get_run_history_core(
    db: &AppDatabase,
    topic_id: i32,
) -> Result<Vec<BotGroupRunInfo>, AppCommandError> {
    Ok(groups::get_run_history(&db.conn, topic_id).await?)
}

pub async fn bot_group_stop_run_core(
    db: &AppDatabase,
    run_id: i32,
) -> Result<Vec<String>, AppCommandError> {
    let host = host()?;
    let connections = groups::stop_run(&db.conn, run_id).await?;
    crate::automation::engine::BOT_RUN_CHANGED.notify_one();
    for id in &connections {
        if let Some(state) = host.manager.get_state(id).await {
            if state.read().await.bot_capabilities.is_some() {
                host.disconnect(id).await;
            }
        }
    }
    changed();
    host.wake.notify_one();
    tracing::info!(
        run_id,
        connections = connections.len(),
        "[bot-groups] Run stopped"
    );
    Ok(connections)
}
