use super::{BrowserEngineKind, BrowserRuntimeStatus, BrowserSessionManager};
use crate::{app_state::AppState, managed_environment as environment};
use axum::{http::StatusCode, Extension, Json};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, OnceLock,
};
use tokio::sync::Mutex;

type Failure = (StatusCode, Json<Value>);
type Response = Result<Json<Value>, Failure>;
static DESKTOP: OnceLock<Desktop> = OnceLock::new();

struct Desktop {
    manager: BrowserSessionManager,
    path: PathBuf,
    full: AtomicBool,
    error: Mutex<Option<String>>,
}

#[derive(Deserialize, Serialize, Default)]
struct Preferences {
    full: bool,
    hidden: bool,
}

impl Desktop {
    fn new(state: &AppState) -> Self {
        let path = state.data_dir.join("gpui-browser.json");
        let prefs = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Preferences>(&bytes).ok())
            .unwrap_or_default();
        let mut manager = BrowserSessionManager::new(super::lightweight());
        manager.runtime = Some(Arc::new(crate::browser::runtime::BrowserRuntime::new(
            state.data_dir.clone(),
        )));
        manager.resource_governor = Some(Arc::new(
            crate::browser::resource_gate::BrowserResourceGovernor::new(
                state.connection_manager.clone_ref(),
            ),
        ));
        manager
            .managed_browser_enabled
            .store(!prefs.hidden, Ordering::Release);
        Self {
            manager,
            path,
            full: AtomicBool::new(prefs.full),
            error: Mutex::new(None),
        }
    }

    fn save(&self, prefs: Preferences) -> Result<(), Failure> {
        let error = || failure("浏览器设置保存失败，请检查数据目录权限。");
        let mut file = tempfile::NamedTempFile::new_in(self.path.parent().ok_or_else(error)?)
            .map_err(|_| error())?;
        serde_json::to_writer(file.as_file_mut(), &prefs).map_err(|_| error())?;
        file.persist(&self.path).map_err(|_| error())?;
        self.full.store(prefs.full, Ordering::Release);
        self.manager
            .managed_browser_enabled
            .store(!prefs.hidden, Ordering::Release);
        Ok(())
    }
}

pub(super) fn shared(state: &AppState) -> BrowserSessionManager {
    DESKTOP.get_or_init(|| Desktop::new(state)).manager.clone()
}

fn failure(message: &str) -> Failure {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({"message": message})),
    )
}

async fn installed() -> Result<bool, Failure> {
    tokio::task::spawn_blocking(|| {
        environment::entrypoint("chromix", "chromix").is_some()
            && environment::entrypoint("agent-browser", "agent-browser").is_some()
    })
    .await
    .map_err(|_| failure("完整内核校验任务异常，请重新检测"))
}

impl BrowserSessionManager {
    pub(in crate::browser) async fn is_native_browser(&self) -> bool {
        self.state
            .read()
            .await
            .capability
            .engine
            .as_ref()
            .is_none_or(|engine| engine.kind == BrowserEngineKind::Webview)
    }

    // 调用者持有 tab_open_lock，保持已有页面、下载和 Agent 回合的内核不变。
    pub(in crate::browser) async fn apply_selected_capability(&self) -> bool {
        let fixed = {
            let state = self.state.read().await;
            !state.tabs.is_empty()
                || matches!(
                    state.runtime.status,
                    BrowserRuntimeStatus::Starting
                        | BrowserRuntimeStatus::Running
                        | BrowserRuntimeStatus::Recovering
                        | BrowserRuntimeStatus::Stopping
                )
        };
        if fixed {
            return self.is_native_browser().await;
        }
        let Some(desktop) = DESKTOP.get() else {
            return true;
        };
        let mut error = None;
        let mut capability = super::lightweight();
        if desktop.full.load(Ordering::Acquire) {
            if let Some(runtime) = &self.runtime {
                match runtime.verify().await {
                    Ok(verified) => capability = verified,
                    Err(e) => {
                        tracing::warn!(code=?e.code, "GPUI full browser unavailable");
                        error = Some(
                            "完整内核校验失败，已使用轻量浏览器。请检查并修复组件。".to_owned(),
                        );
                    }
                }
            }
        }
        *desktop.error.lock().await = error;
        self.set_capability(capability).await;
        self.is_native_browser().await
    }
}

async fn report(manager: &BrowserSessionManager) -> Response {
    let desktop = DESKTOP
        .get()
        .ok_or_else(|| failure("浏览器服务尚未初始化。"))?;
    let installed = installed().await?;
    let _guard = manager.tab_open_lock.lock().await;
    let native = manager.apply_selected_capability().await;
    let enabled = desktop.full.load(Ordering::Acquire);
    let error = desktop.error.lock().await.clone();
    let transfer_error = manager.native.full_error.lock().await.clone();
    let pending = error.is_none()
        && native == (enabled && installed)
        && manager.state.read().await.runtime.status == BrowserRuntimeStatus::Running;
    Ok(Json(json!({
        "fullBrowserEnabled": enabled,
        "fullBrowserInstalled": installed,
        "activeEngine": if native { "webview" } else { "chromix" },
        "controllerVersion": manager.state.read().await.capability.sidecar_version.clone(),
        "canSwitch": true,
        "pending": pending,
        "fullBrowserError": error.or(transfer_error)
    })))
}

pub(super) async fn settings(Extension(manager): Extension<BrowserSessionManager>) -> Response {
    report(&manager).await
}

#[derive(Deserialize)]
pub(super) struct Toggle {
    enabled: bool,
}

async fn save(
    manager: &BrowserSessionManager,
    full: Option<bool>,
    visible: Option<bool>,
) -> Result<(), Failure> {
    let desktop = DESKTOP
        .get()
        .ok_or_else(|| failure("浏览器服务尚未初始化。"))?;
    let _guard = manager.browser_visibility_lock.lock().await;
    let current = desktop.full.load(Ordering::Acquire);
    let shown = manager.managed_browser_enabled();
    let selected = full.unwrap_or(current);
    let shown_next = visible.unwrap_or(shown);
    if current != selected || shown != shown_next {
        desktop.save(Preferences {
            full: selected,
            hidden: !shown_next,
        })?;
        tracing::info!(
            full = selected,
            visible = shown_next,
            "GPUI browser preferences saved"
        );
    }
    Ok(())
}

pub(super) async fn select(
    Extension(manager): Extension<BrowserSessionManager>,
    Json(toggle): Json<Toggle>,
) -> Response {
    save(&manager, Some(toggle.enabled), None).await?;
    report(&manager).await
}

pub(super) async fn visibility(
    Extension(manager): Extension<BrowserSessionManager>,
    Json(toggle): Json<Toggle>,
) -> Response {
    save(&manager, None, Some(toggle.enabled)).await?;
    if !toggle.enabled {
        manager.cancel_user_action_requests(Vec::new()).await;
        manager.window_open_requests.lock().await.clear();
    }
    Ok(Json(json!({"visible":manager.managed_browser_enabled()})))
}

pub(super) async fn install(
    Extension(state): Extension<Arc<AppState>>,
    Extension(manager): Extension<BrowserSessionManager>,
) -> Response {
    let _writer = environment::lock_writer().await;
    let request = environment::RepairRequest {
        task_id: "browser-full-engine",
        component: Some("chromix"),
    };
    environment::repair_with_progress(request, &state.emitter, |_| {})
        .await
        .map_err(|reason| {
            if reason.contains("缺少环境修复程序") {
                failure("安装目录缺少环境修复程序，请检查工作台安装。")
            } else if reason.contains("完整浏览器组件尚未发布") {
                failure("当前版本暂未提供完整浏览器组件，可继续使用轻量浏览器。")
            } else {
                failure("浏览器组件修复失败，请检查网络和运行环境后重试")
            }
        })?;
    if let Some(runtime) = &manager.runtime {
        runtime.invalidate_dependencies().await;
    }
    if !installed().await? {
        return Err(failure("完整内核未通过安装后校验，请重新检测"));
    }
    report(&manager).await
}
