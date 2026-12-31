use super::{conversation_window::appearance::build_window, route_with_new_remote_window};
use crate::app_error::AppCommandError;
use serde::Deserialize;
use std::{collections::HashMap, sync::Mutex, time::Duration};
use tauri::{Manager, WebviewWindow};
use tokio::sync::oneshot;

const OPEN_TIMEOUT: Duration = Duration::from_secs(780);
const WINDOW_PREFIXES: [&str; 3] = [
    "workbench-single-window-",
    "workbench-project-window-",
    "workbench-page-window-",
];
type Ready = oneshot::Sender<Result<(), String>>;
#[derive(Default)]
pub struct PluginWindowState(Mutex<HashMap<String, Ready>>);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginPanelWindowRequest {
    pub conversation_id: Option<i64>,
    pub plugin_slug: String,
    pub app_key: String,
    pub expected_version: String,
    pub label: String,
    pub relay_id: String,
}

#[tauri::command]
pub async fn open_plugin_panel_window(
    window: WebviewWindow,
    request: PluginPanelWindowRequest,
    remote_connection_id: Option<i32>,
) -> Result<String, AppCommandError> {
    let route = route(&request)?;
    let app = window.app_handle();
    let label = window_label(&window, &request, remote_connection_id).await;
    if reveal_existing(app, &label)? {
        return Ok(label);
    }
    let (route, remote_id) = route_with_new_remote_window(route, remote_connection_id);
    let (sender, receiver) = oneshot::channel();
    register_open(app, &label, sender)?;
    let result = async {
        build_window(app, &label, (route, remote_id.as_deref()))?;
        let target = app
            .get_webview_window(&label)
            .ok_or_else(|| invalid("插件窗口已关闭"))?;
        watch_close(&target);
        tokio::time::timeout(OPEN_TIMEOUT, receiver)
            .await
            .map_err(|_| invalid("插件窗口打开超时，原页面已保留"))?
            .map_err(|_| invalid("插件窗口已关闭，原页面已保留"))?
            .map_err(|message| invalid(&message))?;
        target.show().map_err(|error| invalid(&error.to_string()))?;
        if let Err(error) = target.set_focus() {
            tracing::warn!(%error, "[plugin-window] focus failed");
        }
        Ok::<(), AppCommandError>(())
    }
    .await;
    app.state::<PluginWindowState>()
        .0
        .lock()
        .unwrap()
        .remove(&label);
    if let Err(error) = result {
        if let Some(target) = app.get_webview_window(&label) {
            let _ = target.destroy();
        }
        tracing::warn!(plugin = %request.plugin_slug, %error, "[plugin-window] open failed");
        return Err(error);
    }
    tracing::info!(plugin = %request.plugin_slug, conversation_id = ?request.conversation_id, "[plugin-window] ready");
    Ok(label)
}

fn reveal_existing(app: &tauri::AppHandle, label: &str) -> Result<bool, AppCommandError> {
    let state = app.state::<PluginWindowState>();
    if state.0.lock().unwrap().contains_key(label) {
        return Err(invalid("此插件正在启动"));
    }
    let Some(existing) = app.get_webview_window(label) else {
        return Ok(false);
    };
    existing
        .unminimize()
        .and_then(|_| existing.show())
        .and_then(|_| existing.set_focus())
        .map_err(|error| invalid(&error.to_string()))?;
    Ok(true)
}

// 只有本机能核实账号和安装范围。远程连接及普通面板继续使用独立的随机窗口。
async fn window_label(
    window: &WebviewWindow,
    request: &PluginPanelWindowRequest,
    remote: Option<i32>,
) -> String {
    use sha2::{Digest, Sha256};
    let fresh = || format!("plugin-{}", uuid::Uuid::new_v4());
    if remote.is_some()
        || !WINDOW_PREFIXES
            .iter()
            .any(|prefix| request.app_key.starts_with(*prefix))
    {
        return fresh();
    }
    let Some(scope) = local_scope(request).await else {
        return fresh();
    };
    let identity = serde_json::json!([
        window.label(),
        scope,
        request.conversation_id,
        request.plugin_slug,
        request.app_key,
        request.expected_version
    ]);
    format!(
        "plugin-{:x}",
        Sha256::digest(identity.to_string().as_bytes())
    )
}

async fn local_scope(request: &PluginPanelWindowRequest) -> Option<(String, String)> {
    use crate::plugin_runtime::{global, recovery, registry};
    let db = global::database()?;
    let scope = crate::commands::mcp_cli_config::account_scope(&db)
        .await
        .ok()?;
    let snapshot = registry::global_snapshot()?;
    let plugin = snapshot.plugins.get(&request.plugin_slug)?;
    let pointer = recovery::read_pointer(std::path::Path::new(&plugin.install_root))?;
    if !plugin.available
        || pointer.account_scope != scope
        || pointer.version != request.expected_version
    {
        return None;
    }
    Some((scope, plugin.permissions_digest.clone()))
}

fn register_open(app: &tauri::AppHandle, label: &str, sender: Ready) -> Result<(), AppCommandError> {
    let state = app.state::<PluginWindowState>();
    let mut requests = state.0.lock().unwrap();
    if requests.contains_key(label) {
        return Err(invalid("此插件正在启动"));
    }
    requests.insert(label.to_owned(), sender);
    Ok(())
}

fn route(request: &PluginPanelWindowRequest) -> Result<String, AppCommandError> {
    let studio = request.plugin_slug == "iyw-openfilm" && request.app_key == "iyw-openfilm-studio";
    if request.conversation_id == Some(0)
        || (!studio && request.conversation_id.is_none())
        || request.plugin_slug.trim().is_empty()
        || request.app_key.trim().is_empty()
        || request.expected_version.trim().is_empty()
        || (!studio && uuid::Uuid::parse_str(&request.relay_id).is_err())
    {
        return Err(invalid("插件窗口参数无效"));
    }
    Ok(format!(
        "plugin-window?conversationId={}&pluginSlug={}&appKey={}&version={}&label={}&relayId={}",
        request
            .conversation_id
            .map(|id| id.to_string())
            .unwrap_or_default(),
        urlencoding::encode(&request.plugin_slug),
        urlencoding::encode(&request.app_key),
        urlencoding::encode(&request.expected_version),
        urlencoding::encode(&request.label),
        urlencoding::encode(&request.relay_id)
    ))
}

fn watch_close(window: &WebviewWindow) {
    let app = window.app_handle().clone();
    let label = window.label().to_owned();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            app.state::<PluginWindowState>()
                .0
                .lock()
                .unwrap()
                .remove(&label);
        }
    });
}

#[tauri::command]
pub fn plugin_panel_window_ready(window: WebviewWindow, error: Option<String>) {
    let app = window.app_handle();
    if let Some(sender) = app
        .state::<PluginWindowState>()
        .0
        .lock()
        .unwrap()
        .remove(window.label())
    {
        let _ = sender.send(error.map_or(Ok(()), Err));
    }
}

fn invalid(message: &str) -> AppCommandError {
    AppCommandError::configuration_invalid(message)
}
