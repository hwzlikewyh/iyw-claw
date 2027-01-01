//! 沿用桌面检查周期。下载不改变当前连接、权限或组件激活状态。
use super::{Host, Operation, Section, PREFETCH_LIMIT};
use crate::update::preferences;
use futures_util::{stream, StreamExt};
use sea_orm::DatabaseConnection;
use tauri::Manager;

static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(crate) fn schedule(app: &tauri::AppHandle) {
    let Ok(guard) = RUNNING.try_lock() else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _guard = guard;
        let db = app.state::<crate::db::AppDatabase>();
        let manager = app.state::<crate::acp::manager::ConnectionManager>();
        let catalog = app.state::<crate::acp::version_center::CatalogStore>();
        let emitter = crate::web::event_bridge::EventEmitter::Tauri(app.clone());
        for section in [Section::Agents, Section::Environment] {
            if !enabled(&db.conn).await {
                continue;
            }
            let Ok(inventory) = super::inventory(&db, &catalog, section).await else {
                continue;
            };
            let pending = inventory.items.into_iter().filter(|row| row.can_download);
            // 安装向导的环境操作使用独占写锁，多个环境任务仍按序提交。
            let limit = if matches!(section, Section::Environment) {
                1
            } else {
                PREFETCH_LIMIT
            };
            stream::iter(pending)
                .for_each_concurrent(limit, |item| {
                    let host = Host {
                        db: &db,
                        manager: &manager,
                        emitter: &emitter,
                    };
                    async move {
                        if !enabled(&host.db.conn).await {
                            return;
                        }
                        let operation = Operation {
                            target: item.target,
                            prepare_only: true,
                        };
                        let _ = super::operate(host, operation).await;
                    }
                })
                .await;
        }
    });
}

async fn enabled(conn: &DatabaseConnection) -> bool {
    if crate::desktop_shutdown::is_quitting() {
        return false;
    }
    let Ok(prefs) = preferences::load(conn).await else {
        return false;
    };
    prefs.auto_check && prefs.auto_download
}
