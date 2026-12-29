//! 只返回当前宿主可操作的版本清单。安装时重新读取本地状态和发布策略。
mod agents;
#[cfg(feature = "tauri-runtime")]
pub(crate) mod background;
pub(crate) mod cache;
mod environment;

use crate::acp::manager::ConnectionManager;
use crate::acp::version_center::CatalogStore;
use crate::app_error::AppCommandError;
use crate::db::AppDatabase;
use crate::web::event_bridge::EventEmitter;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Agent,
    Environment,
    Component,
    Skill,
    Plugin,
    Connector,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub kind: Kind,
    pub id: String,
    pub installed: String,
    pub version: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    #[serde(flatten)]
    pub target: Target,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    pub status: &'static str,
    pub note: Option<String>,
    pub can_download: bool,
}

impl Item {
    pub(crate) fn new(target: Target, name: String, status: &'static str) -> Self {
        Self {
            target,
            name,
            slug: None,
            status,
            note: None,
            can_download: false,
        }
    }
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub items: Vec<Item>,
    pub incomplete: bool,
    pub device: Option<Device>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub os: &'static str,
    pub arch: &'static str,
    pub system_version: Option<String>,
    pub managed: bool,
    pub app_update: bool,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    Agents,
    Environment,
    Market,
    Connectors,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Operation {
    pub target: Target,
    pub prepare_only: bool,
}

pub struct Host<'a> {
    pub db: &'a AppDatabase,
    pub manager: &'a ConnectionManager,
    pub emitter: &'a EventEmitter,
}

pub(crate) fn stale() -> AppCommandError {
    AppCommandError::invalid_input("本地版本或更新计划已变化，请重新检查更新")
}

pub(crate) fn app_update_supported() -> bool {
    #[cfg(all(feature = "tauri-runtime", target_os = "linux"))]
    {
        return std::env::var_os("APPIMAGE").is_some_and(|p| std::path::Path::new(&p).is_file())
            || crate::update::linux_extracted::managed_app_dir()
                .ok()
                .flatten()
                .is_some();
    }
    #[cfg(not(all(feature = "tauri-runtime", target_os = "linux")))]
    {
        true
    }
}

pub(crate) fn newer(installed: &str, version: &str) -> bool {
    let parse = |s: &str| semver::Version::parse(s.trim_start_matches(['v', 'V']));
    match (parse(installed), parse(version)) {
        (Ok(old), Ok(new)) => new.cmp_precedence(&old).is_gt(),
        _ => false,
    }
}

pub async fn inventory(
    db: &AppDatabase,
    catalog: &CatalogStore,
    section: Section,
) -> Result<Inventory, AppCommandError> {
    let result = match section {
        Section::Agents => agents::inventory(&db.conn, catalog).await,
        Section::Environment => environment::inventory().await,
        Section::Market => super::skill_market::updates::inventory(&db.conn).await,
        Section::Connectors => super::mcp::updates::inventory(&db.conn).await,
    };
    if let Err(error) = &result {
        tracing::warn!(code = ?error.code, "[update-center] inventory unavailable");
    }
    result
}

pub(super) static MUTATION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
// 手动安装和激活仍然互斥。各窗口和定时检查共享两个预下载名额。
pub(super) const PREFETCH_LIMIT: usize = 2;
static PREFETCH: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(PREFETCH_LIMIT);

pub(super) async fn prefetch_slot() -> Result<tokio::sync::SemaphorePermit<'static>, AppCommandError>
{
    PREFETCH
        .acquire()
        .await
        .map_err(|_| AppCommandError::io_error("预下载服务已停止"))
}

async fn prefetch_enabled(db: &AppDatabase, kind: Kind) -> Result<bool, AppCommandError> {
    match kind {
        Kind::Skill | Kind::Plugin | Kind::Connector => {
            let prefs = super::system_settings::load_skill_auto_update_settings(&db.conn).await?;
            Ok(prefs.enabled || prefs.download_only)
        }
        _ => {
            let prefs = crate::update::preferences::load(&db.conn).await?;
            Ok(prefs.auto_check && prefs.auto_download)
        }
    }
}

pub async fn operate(host: Host<'_>, operation: Operation) -> Result<String, AppCommandError> {
    let target = &operation.target;
    let preparing = operation.prepare_only;
    let (_permit, _guard) = if preparing {
        (Some(prefetch_slot().await?), None)
    } else {
        let guard = MUTATION
            .try_lock()
            .map_err(|_| AppCommandError::already_exists("另一个更新正在进行"))?;
        (None, Some(guard))
    };
    if preparing && !prefetch_enabled(host.db, target.kind).await? {
        return Ok("skipped".into());
    }
    let _activity = if preparing {
        None
    } else {
        Some(
            host.manager
                .acquire_operation_read()
                .await
                .map_err(|_| AppCommandError::already_exists("正在准备重启，请稍后更新"))?,
        )
    };
    let result = match target.kind {
        Kind::Agent => agents::operate(&host, target, preparing).await,
        Kind::Environment | Kind::Component => environment::operate(&host, target, preparing).await,
        Kind::Skill | Kind::Plugin => {
            super::skill_market::updates::operate(&host.db.conn, target, preparing).await
        }
        Kind::Connector => super::mcp::updates::operate(&host.db.conn, target, preparing).await,
    };
    match &result {
        Ok(status) => {
            tracing::info!(kind = ?target.kind, preparing, status, "[update-center] operation finished")
        }
        Err(error) => {
            tracing::warn!(kind = ?target.kind, preparing, code = ?error.code, "[update-center] operation failed")
        }
    }
    result
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn update_center_inventory(
    db: tauri::State<'_, AppDatabase>,
    catalog: tauri::State<'_, CatalogStore>,
    section: Section,
) -> Result<Inventory, AppCommandError> {
    inventory(&db, &catalog, section).await
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn update_center_operation(
    app: tauri::AppHandle,
    db: tauri::State<'_, AppDatabase>,
    manager: tauri::State<'_, ConnectionManager>,
    operation: Operation,
) -> Result<String, AppCommandError> {
    let refresh = operation.refresh_sessions();
    let emitter = EventEmitter::Tauri(app.clone());
    let result = operate(
        Host {
            db: &db,
            manager: &manager,
            emitter: &emitter,
        },
        operation,
    )
    .await;
    if refresh && result.is_ok() {
        super::mcp::refresh_tauri(&app, &db).await;
    }
    result
}

impl Operation {
    pub fn refresh_sessions(&self) -> bool {
        !self.prepare_only
            && matches!(
                self.target.kind,
                Kind::Skill | Kind::Plugin | Kind::Connector
            )
    }
}
