use std::collections::HashMap;
#[cfg(target_os = "macos")]
use std::sync::atomic::AtomicU32;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering as AtomicOrdering};
use std::sync::Mutex;

use sea_orm::DatabaseConnection;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::app_error::AppCommandError;
use crate::db::service::app_metadata_service;
use crate::db::AppDatabase;
use crate::models::{FolderDetail, FolderHistoryEntry};

#[cfg(feature = "tauri-runtime")]
mod tray_menu_icons;

mod settings_window;
pub mod conversation_window;
pub mod plugin_window;
#[cfg(target_os = "windows")]
pub(crate) mod workspace;

#[cfg(feature = "tauri-runtime")]
static TRAY_LOCALE_ZH_CN: AtomicBool = AtomicBool::new(false);

/// Base traffic-light position (logical px) at 100 % zoom.
#[cfg(target_os = "macos")]
const TRAFFIC_LIGHT_X: f64 = 12.0;
#[cfg(target_os = "macos")]
const TRAFFIC_LIGHT_Y: f64 = 17.0;

#[cfg(target_os = "macos")]
static CURRENT_ZOOM: AtomicU32 = AtomicU32::new(100);

#[cfg(target_os = "macos")]
fn traffic_light_position() -> tauri::LogicalPosition<f64> {
    let zoom = CURRENT_ZOOM.load(AtomicOrdering::Relaxed) as f64;
    // Only Y scales with zoom: overlay content shifts vertically with
    // font-size changes, but the horizontal inset remains constant.
    tauri::LogicalPosition::new(TRAFFIC_LIGHT_X, TRAFFIC_LIGHT_Y * zoom / 100.0)
}

const ZOOM_LEVEL_DB_KEY: &str = "appearance_zoom_level";

#[tauri::command]
pub fn open_devtools(window: tauri::WebviewWindow) {
    tracing::info!(
        window_label = window.label(),
        "[DevTools] opening developer tools"
    );
    window.open_devtools();
}

/// Load saved zoom level from DB and initialize CURRENT_ZOOM.
/// Called once at startup before any window is created.
pub async fn load_saved_zoom(conn: &DatabaseConnection) {
    #[cfg(target_os = "macos")]
    {
        if let Ok(Some(raw)) = app_metadata_service::get_value(conn, ZOOM_LEVEL_DB_KEY).await {
            if let Ok(zoom) = raw.parse::<u32>() {
                let clamped = zoom.clamp(50, 300);
                CURRENT_ZOOM.store(clamped, AtomicOrdering::Relaxed);
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = conn;
    }
}

// ---------------------------------------------------------------------------
// Appearance mode persistence (dark / light / system)
// ---------------------------------------------------------------------------

const APPEARANCE_MODE_DB_KEY: &str = "appearance_mode";

/// Encoded appearance mode: 0 = system (default), 1 = dark, 2 = light.
static CACHED_APPEARANCE_MODE: AtomicU8 = AtomicU8::new(0);

const MODE_SYSTEM: u8 = 0;
const MODE_DARK: u8 = 1;
const MODE_LIGHT: u8 = 2;

fn mode_from_str(s: &str) -> u8 {
    match s {
        "dark" => MODE_DARK,
        "light" => MODE_LIGHT,
        _ => MODE_SYSTEM,
    }
}

/// Load saved appearance mode from DB. Called once at startup.
pub async fn load_saved_appearance_mode(conn: &DatabaseConnection) {
    if let Ok(Some(raw)) = app_metadata_service::get_value(conn, APPEARANCE_MODE_DB_KEY).await {
        CACHED_APPEARANCE_MODE.store(mode_from_str(&raw), AtomicOrdering::Relaxed);
    }
}

pub struct SettingsWindowState {
    opening: tokio::sync::Mutex<()>,
    windows: Mutex<HashMap<String, SettingsWindowContext>>,
}

struct SettingsWindowContext {
    owner_label: String,
    remote_window_id: Option<String>,
}

pub struct CommitWindowState {
    owner_by_commit_label: Mutex<HashMap<String, String>>,
}

/// Detect macOS system dark mode via `defaults read`.
/// Result is cached for the process lifetime via `OnceLock`.
#[cfg(target_os = "macos")]
fn is_system_dark_mode() -> bool {
    use std::sync::OnceLock;
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        crate::process::std_command("defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .output()
            .map(|o| o.status.success()) // key exists only in dark mode
            .unwrap_or(false)
    })
}

/// Detect Windows system dark mode via registry query.
/// `AppsUseLightTheme`: 0 = dark, 1 = light.
/// Uses `crate::process::std_command` to avoid flashing a console window.
/// On pre-1809 Windows where the key is absent, defaults to light mode.
#[cfg(target_os = "windows")]
fn is_system_dark_mode() -> bool {
    use std::sync::OnceLock;
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        crate::process::std_command("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ])
            .output()
            .ok()
            .and_then(|o| {
                let stdout = String::from_utf8_lossy(&o.stdout);
                // Output: "    AppsUseLightTheme    REG_DWORD    0x0"
                // Extract the last token on the matching line to avoid
                // substring false-positives (e.g. "0x00000001" contains "0x0").
                stdout
                    .lines()
                    .find(|l| l.contains("AppsUseLightTheme"))
                    .map(|line| {
                        line.split_whitespace()
                            .last()
                            .map(|val| val == "0x0" || val == "0x00000000")
                            .unwrap_or(false)
                    })
            })
            .unwrap_or(false)
    })
}

/// Detect Linux system dark mode via desktop environment settings.
/// Covers GNOME (gsettings) and KDE Plasma (kreadconfig5/6).
/// Falls back to light mode on unsupported desktops (XFCE, etc.).
#[cfg(target_os = "linux")]
fn is_system_dark_mode() -> bool {
    use std::sync::OnceLock;
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        // GNOME 42+: color-scheme = 'prefer-dark'
        if let Ok(output) = crate::process::std_command("gsettings")
            .args(["get", "org.gnome.desktop.interface", "color-scheme"])
            .output()
        {
            let s = String::from_utf8_lossy(&output.stdout);
            if s.contains("prefer-dark") {
                return true;
            }
        }
        // Older GNOME / GTK: theme name contains "dark"
        if let Ok(output) = crate::process::std_command("gsettings")
            .args(["get", "org.gnome.desktop.interface", "gtk-theme"])
            .output()
        {
            let s = String::from_utf8_lossy(&output.stdout).to_lowercase();
            if s.contains("dark") {
                return true;
            }
        }
        // KDE Plasma 5/6: ColorScheme name contains "dark"
        for cmd in ["kreadconfig6", "kreadconfig5"] {
            if let Ok(output) = crate::process::std_command(cmd)
                .args(["--group", "General", "--key", "ColorScheme"])
                .output()
            {
                let s = String::from_utf8_lossy(&output.stdout).to_lowercase();
                if s.contains("dark") {
                    return true;
                }
            }
        }
        false
    })
}

/// Determine whether the window should use a dark background, considering
/// both the user's explicit preference (from DB) and the OS appearance.
fn should_use_dark_background() -> bool {
    match CACHED_APPEARANCE_MODE.load(AtomicOrdering::Relaxed) {
        MODE_DARK => true,
        MODE_LIGHT => false,
        _ => is_system_dark_mode(), // "system" or unknown — follow OS
    }
}

pub(crate) fn apply_platform_window_style<'a, R, M>(
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M>
where
    R: tauri::Runtime,
    M: tauri::Manager<R>,
{
    #[cfg(target_os = "macos")]
    {
        let builder = if should_use_dark_background() {
            // oklch(0.145 0 0) ≈ rgb(9,9,11) — matches CSS --background in dark mode
            builder.background_color(tauri::window::Color(9, 9, 11, 255))
        } else {
            builder
        };
        builder
            .hidden_title(true)
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .traffic_light_position(traffic_light_position())
    }

    #[cfg(target_os = "windows")]
    {
        let builder = if should_use_dark_background() {
            builder.background_color(tauri::window::Color(9, 9, 11, 255))
        } else {
            builder
        };
        // transparent(true) is required so the OS composites the rounded
        // corners cut by CSS border-radius against the desktop background
        // instead of the solid window background colour.
        builder.decorations(false).transparent(true)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        // Linux: drop the native GTK title bar so it doesn't stack on top of
        // the app's own toolbar (the "double title bar"). The frontend then
        // renders custom window controls + resize grips, mirroring Windows.
        let builder = if should_use_dark_background() {
            builder.background_color(tauri::window::Color(9, 9, 11, 255))
        } else {
            builder
        };
        builder.decorations(false)
    }
}

#[cfg(target_os = "windows")]
fn ensure_windows_undecorated(window: &tauri::WebviewWindow) {
    if let Err(error) = window.set_decorations(false) {
        tracing::warn!(
            window_label = window.label(),
            error = %error,
            "[window] failed to apply undecorated style"
        );
    }
}

#[cfg(not(target_os = "windows"))]
fn ensure_windows_undecorated(_window: &tauri::WebviewWindow) {}

/// Apply platform-specific post-creation setup.
pub(crate) fn post_window_setup(window: &tauri::WebviewWindow) {
    ensure_windows_undecorated(window);
    #[cfg(target_os = "windows")]
    if window.label() == "main" {
        workspace::observe_size(window);
    }
}

impl SettingsWindowState {
    pub fn new() -> Self {
        Self {
            opening: tokio::sync::Mutex::new(()),
            windows: Mutex::new(HashMap::new()),
        }
    }

    fn set_window(
        &self,
        settings_label: &str,
        owner_label: &str,
        remote_window_id: Option<String>,
    ) {
        if settings_label == owner_label {
            return;
        }
        if let Ok(mut windows) = self.windows.lock() {
            let context = SettingsWindowContext {
                owner_label: owner_label.to_string(),
                remote_window_id,
            };
            windows.insert(settings_label.to_string(), context);
        }
    }

    fn remote_window_id(&self, settings_label: &str) -> Option<String> {
        self.windows
            .lock()
            .ok()?
            .get(settings_label)?
            .remote_window_id
            .clone()
    }

    fn take_owner(&self, settings_label: &str) -> Option<String> {
        self.windows
            .lock()
            .ok()?
            .remove(settings_label)
            .map(|context| context.owner_label)
    }
}

impl Default for SettingsWindowState {
    fn default() -> Self {
        Self::new()
    }
}

impl CommitWindowState {
    pub fn new() -> Self {
        Self {
            owner_by_commit_label: Mutex::new(HashMap::new()),
        }
    }

    fn set_owner(&self, commit_label: String, owner_label: String) {
        if let Ok(mut owners) = self.owner_by_commit_label.lock() {
            owners.insert(commit_label, owner_label);
        }
    }

    fn take_owner(&self, commit_label: &str) -> Option<String> {
        self.owner_by_commit_label
            .lock()
            .ok()
            .and_then(|mut owners| owners.remove(commit_label))
    }
}

impl Default for CommitWindowState {
    fn default() -> Self {
        Self::new()
    }
}

fn normalize_agent_query(agent_type: Option<&str>) -> Option<String> {
    let raw = agent_type?.trim();
    if raw.is_empty() {
        return None;
    }
    if raw
        .chars()
        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
    {
        return Some(raw.to_string());
    }
    None
}

fn append_query_param(route: String, key: &str, value: &str) -> String {
    if route.contains('?') {
        format!("{route}&{key}={value}")
    } else {
        format!("{route}?{key}={value}")
    }
}

fn append_remote_context(
    route: String,
    remote_connection_id: Option<i32>,
    remote_window_id: Option<&str>,
) -> String {
    let Some(id) = remote_connection_id else {
        return route;
    };
    let route = append_query_param(route, "remoteConnectionId", &id.to_string());
    match remote_window_id {
        Some(window_id) => append_query_param(route, "remoteWindowId", window_id),
        None => route,
    }
}

fn route_with_new_remote_window(
    route: String,
    remote_connection_id: Option<i32>,
) -> (String, Option<String>) {
    let remote_window_id = remote_connection_id
        .map(|_| crate::commands::remote_workspace::new_remote_window_instance_id());
    let route = append_remote_context(route, remote_connection_id, remote_window_id.as_deref());
    (route, remote_window_id)
}

fn register_remote_window_cleanup(
    app: &AppHandle,
    window: &tauri::WebviewWindow,
    remote_window_id: Option<&str>,
) {
    let Some(remote_window_id) = remote_window_id else {
        return;
    };
    if let Some(proxy) =
        app.try_state::<std::sync::Arc<crate::commands::remote_proxy::RemoteProxyState>>()
    {
        proxy
            .inner()
            .register_window_instance_cleanup(window, remote_window_id.to_string());
    }
}

// ---------------------------------------------------------------------------
// Window title localization
// ---------------------------------------------------------------------------
//
// Window titles are set at creation time and not refreshed on locale change,
// which mirrors the behavior of native OS dialogs across the app. Translations
// live in Rust (not the frontend i18n JSON) because the title is applied via
// Tauri's window builder before the webview boots.

struct WindowTitles {
    settings: &'static str,
    commit: &'static str,
    merge: &'static str,
    stash: &'static str,
    push: &'static str,
}

fn window_titles_for(locale: crate::models::system::AppLocale) -> WindowTitles {
    use crate::models::system::AppLocale;
    match locale {
        AppLocale::ZhCn => WindowTitles {
            settings: "设置",
            commit: "提交代码",
            merge: "解决冲突",
            stash: "储藏",
            push: "推送",
        },
        AppLocale::En => WindowTitles {
            settings: "Settings",
            commit: "Commit",
            merge: "Resolve Conflicts",
            stash: "Stash",
            push: "Push",
        },
    }
}

// When the frontend passes an explicit `locale`, use it — that's the
// authoritative effective locale (see lib/i18n.ts::getCurrentEffectiveAppLocale).
// Falling back to the DB only matters for callers that bypass the JS wrappers
// (e.g. a future HTTP client, internal tests).
async fn resolve_window_titles(
    conn: &DatabaseConnection,
    explicit: Option<crate::models::system::AppLocale>,
) -> WindowTitles {
    if let Some(locale) = explicit {
        return window_titles_for(locale);
    }
    let locale = crate::commands::system_settings::load_system_language_settings(conn)
        .await
        .map(|settings| settings.language)
        .unwrap_or_default();
    window_titles_for(locale)
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn open_folder_window(
    app: AppHandle,
    db: tauri::State<'_, AppDatabase>,
    path: String,
) -> Result<FolderDetail, AppCommandError> {
    // Single-window workspace: upsert the folder (is_open = true), and return
    // the full detail for the frontend to add to its workspace state.
    let entry = crate::db::service::folder_service::add_folder(&db.conn, &path)
        .await
        .map_err(AppCommandError::from)?;

    let folder = crate::db::service::folder_service::get_folder_by_id(&db.conn, entry.id)
        .await
        .map_err(AppCommandError::from)?
        .ok_or_else(|| AppCommandError::not_found("Folder not found after add"))?;

    // Bring the main window to focus if it exists
    if let Some(main) = app.get_webview_window("main") {
        #[cfg(target_os = "windows")]
        restore_main_window(&main);
        #[cfg(not(target_os = "windows"))]
        {
            let _ = main.unminimize();
            let _ = main.set_focus();
        }
    }

    Ok(folder)
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn open_commit_window(
    app: AppHandle,
    window: tauri::WebviewWindow,
    db: tauri::State<'_, AppDatabase>,
    state: tauri::State<'_, CommitWindowState>,
    folder_id: i32,
    locale: Option<crate::models::system::AppLocale>,
    remote_connection_id: Option<i32>,
) -> Result<(), AppCommandError> {
    let owner_label = window.label().to_string();
    let label = match remote_connection_id {
        Some(remote_id) => format!("remote-commit-{remote_id}-{folder_id}"),
        None => format!("commit-{folder_id}"),
    };

    if let Some(existing) = app.get_webview_window(&label) {
        state.set_owner(label.clone(), owner_label);
        let _ = existing.unminimize();
        existing
            .set_focus()
            .map_err(|e| AppCommandError::window("Failed to focus commit window", e.to_string()))?;
        return Ok(());
    }

    let titles = resolve_window_titles(&db.conn, locale).await;
    let window_title = if remote_connection_id.is_some() {
        titles.commit.to_string()
    } else {
        let folder = crate::db::service::folder_service::get_folder_by_id(&db.conn, folder_id)
            .await
            .map_err(AppCommandError::from)?
            .ok_or_else(|| {
                AppCommandError::not_found(format!("Folder {folder_id} not found"))
                    .with_detail(format!("folder_id={folder_id}"))
            })?;
        format!("{} - {}", titles.commit, folder.name)
    };
    let (url_str, remote_window_id) =
        route_with_new_remote_window(format!("commit?folderId={folder_id}"), remote_connection_id);
    let url = WebviewUrl::App(url_str.into());
    let builder = WebviewWindowBuilder::new(&app, &label, url)
        .title(window_title)
        .inner_size(1220.0, 820.0)
        .min_inner_size(980.0, 620.0)
        .center();
    let builder = builder.parent(&window).map_err(|e| {
        AppCommandError::window("Failed to attach commit window to parent", e.to_string())
    })?;
    let commit_window = apply_platform_window_style(builder)
        .build()
        .map_err(|e| AppCommandError::window("Failed to open commit window", e.to_string()))?;
    register_remote_window_cleanup(&app, &commit_window, remote_window_id.as_deref());
    post_window_setup(&commit_window);
    state.set_owner(label, owner_label);
    commit_window
        .set_focus()
        .map_err(|e| AppCommandError::window("Failed to focus commit window", e.to_string()))?;

    Ok(())
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
#[allow(clippy::too_many_arguments)]
pub async fn open_settings_window(
    app: AppHandle,
    window: tauri::WebviewWindow,
    db: tauri::State<'_, AppDatabase>,
    section: Option<String>,
    agent_type: Option<String>,
    locale: Option<crate::models::system::AppLocale>,
    remote_connection_id: Option<i32>,
    state: tauri::State<'_, SettingsWindowState>,
) -> Result<(), AppCommandError> {
    let titles = resolve_window_titles(&db.conn, locale).await;
    if remote_connection_id.is_none() {
        show_main_window(&app);
    }
    let _opening = state.opening.lock().await;
    let request = settings_window::SettingsWindowRequest {
        section,
        agent_type: normalize_agent_query(agent_type.as_deref()),
        remote_connection_id,
        title: titles.settings,
    };
    settings_window::open(&app, &window, request).map_err(|error| {
        tracing::error!(
            owner_label = window.label(),
            remote_connection_id,
            error = ?error,
            "[settings-window] failed to open settings"
        );
        error
    })
}

pub fn restore_windows_after_settings(
    app: &AppHandle,
    state: &SettingsWindowState,
    settings_window_label: &str,
) {
    tracing::info!(
        window_label = settings_window_label,
        "[settings-window] destroyed"
    );
    if let Some(owner_label) = state.take_owner(settings_window_label) {
        if let Some(window) = app.get_webview_window(&owner_label) {
            let _ = window.set_focus();
        }
    }
}

pub fn restore_window_after_commit(
    app: &AppHandle,
    state: &CommitWindowState,
    commit_window_label: &str,
) {
    if let Some(owner_label) = state.take_owner(commit_window_label) {
        if let Some(window) = app.get_webview_window(&owner_label) {
            let _ = window.set_focus();
        }
    }
}

pub struct MergeWindowState {
    owner_by_merge_label: Mutex<HashMap<String, String>>,
}

impl MergeWindowState {
    pub fn new() -> Self {
        Self {
            owner_by_merge_label: Mutex::new(HashMap::new()),
        }
    }

    fn set_owner(&self, merge_label: String, owner_label: String) {
        if let Ok(mut owners) = self.owner_by_merge_label.lock() {
            owners.insert(merge_label, owner_label);
        }
    }

    fn take_owner(&self, merge_label: &str) -> Option<String> {
        self.owner_by_merge_label
            .lock()
            .ok()
            .and_then(|mut owners| owners.remove(merge_label))
    }
}

impl Default for MergeWindowState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
#[allow(clippy::too_many_arguments)]
pub async fn open_merge_window(
    app: AppHandle,
    window: tauri::WebviewWindow,
    db: tauri::State<'_, AppDatabase>,
    state: tauri::State<'_, MergeWindowState>,
    folder_id: i32,
    operation: String,
    upstream_commit: Option<String>,
    locale: Option<crate::models::system::AppLocale>,
    remote_connection_id: Option<i32>,
) -> Result<(), AppCommandError> {
    let owner_label = window.label().to_string();
    let label = match remote_connection_id {
        Some(remote_id) => format!("remote-merge-{remote_id}-{folder_id}"),
        None => format!("merge-{folder_id}"),
    };

    if let Some(existing) = app.get_webview_window(&label) {
        state.set_owner(label.clone(), owner_label);
        let _ = existing.unminimize();
        existing
            .set_focus()
            .map_err(|e| AppCommandError::window("Failed to focus merge window", e.to_string()))?;
        return Ok(());
    }

    let titles = resolve_window_titles(&db.conn, locale).await;
    let window_title = if remote_connection_id.is_some() {
        titles.merge.to_string()
    } else {
        let folder = crate::db::service::folder_service::get_folder_by_id(&db.conn, folder_id)
            .await
            .map_err(AppCommandError::from)?
            .ok_or_else(|| {
                AppCommandError::not_found(format!("Folder {folder_id} not found"))
                    .with_detail(format!("folder_id={folder_id}"))
            })?;
        format!("{} - {}", titles.merge, folder.name)
    };
    let mut url_str = format!("merge?folderId={folder_id}&operation={operation}");
    if let Some(ref commit) = upstream_commit {
        url_str.push_str(&format!("&upstreamCommit={commit}"));
    }
    let (url_str, remote_window_id) = route_with_new_remote_window(url_str, remote_connection_id);
    let url = WebviewUrl::App(url_str.into());
    let builder = WebviewWindowBuilder::new(&app, &label, url)
        .title(window_title)
        .inner_size(1400.0, 900.0)
        .min_inner_size(1100.0, 650.0)
        .center();
    let builder = builder.parent(&window).map_err(|e| {
        AppCommandError::window("Failed to attach merge window to parent", e.to_string())
    })?;
    let merge_window = apply_platform_window_style(builder)
        .build()
        .map_err(|e| AppCommandError::window("Failed to open merge window", e.to_string()))?;
    register_remote_window_cleanup(&app, &merge_window, remote_window_id.as_deref());
    post_window_setup(&merge_window);
    state.set_owner(label, owner_label);
    merge_window
        .set_focus()
        .map_err(|e| AppCommandError::window("Failed to focus merge window", e.to_string()))?;

    Ok(())
}

pub fn restore_window_after_merge(
    app: &AppHandle,
    state: &MergeWindowState,
    merge_window_label: &str,
) {
    if let Some(owner_label) = state.take_owner(merge_window_label) {
        if let Some(window) = app.get_webview_window(&owner_label) {
            let _ = window.set_focus();
        }
    }
}

/// Clean up dangling merge state when a merge window is closed without
/// completing or aborting. Checks if MERGE_HEAD exists, aborts the merge,
/// and notifies the parent window.
pub async fn cleanup_dangling_merge(app: &AppHandle, merge_window_label: &str) {
    let folder_id: i32 = match merge_window_label
        .strip_prefix("merge-")
        .and_then(|s| s.parse().ok())
    {
        Some(id) => id,
        None => return,
    };

    let db = match app.try_state::<AppDatabase>() {
        Some(db) => db,
        None => return,
    };

    let folder =
        match crate::db::service::folder_service::get_folder_by_id(&db.conn, folder_id).await {
            Ok(Some(f)) => f,
            _ => return,
        };

    // Check if MERGE_HEAD exists
    let check = crate::process::tokio_command("git")
        .args(["rev-parse", "--verify", "MERGE_HEAD"])
        .current_dir(&folder.path)
        .output()
        .await;
    let has_merge_head = check.map(|o| o.status.success()).unwrap_or(false);

    if has_merge_head {
        let _ = crate::process::tokio_command("git")
            .args(["merge", "--abort"])
            .current_dir(&folder.path)
            .output()
            .await;

        let emitter = crate::web::event_bridge::EventEmitter::Tauri(app.clone());
        crate::web::event_bridge::emit_event(
            &emitter,
            "folder://merge-aborted",
            serde_json::json!({ "folder_id": folder_id }),
        );
    }
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn open_stash_window(
    app: AppHandle,
    db: tauri::State<'_, AppDatabase>,
    folder_id: i32,
    locale: Option<crate::models::system::AppLocale>,
    remote_connection_id: Option<i32>,
) -> Result<(), AppCommandError> {
    let label = match remote_connection_id {
        Some(remote_id) => format!("remote-stash-{remote_id}-{folder_id}"),
        None => format!("stash-{folder_id}"),
    };

    if let Some(existing) = app.get_webview_window(&label) {
        post_window_setup(&existing);
        let _ = existing.unminimize();
        existing
            .set_focus()
            .map_err(|e| AppCommandError::window("Failed to focus stash window", e.to_string()))?;
        return Ok(());
    }

    let titles = resolve_window_titles(&db.conn, locale).await;
    let window_title = if remote_connection_id.is_some() {
        titles.stash.to_string()
    } else {
        let folder = crate::db::service::folder_service::get_folder_by_id(&db.conn, folder_id)
            .await
            .map_err(AppCommandError::from)?
            .ok_or_else(|| {
                AppCommandError::not_found(format!("Folder {folder_id} not found"))
                    .with_detail(format!("folder_id={folder_id}"))
            })?;
        format!("{} - {}", titles.stash, folder.name)
    };
    let (url_str, remote_window_id) =
        route_with_new_remote_window(format!("stash?folderId={folder_id}"), remote_connection_id);
    let url = WebviewUrl::App(url_str.into());
    let builder = WebviewWindowBuilder::new(&app, &label, url)
        .title(window_title)
        .inner_size(1100.0, 700.0)
        .min_inner_size(800.0, 500.0)
        .center();
    let stash_window = apply_platform_window_style(builder)
        .build()
        .map_err(|e| AppCommandError::window("Failed to open stash window", e.to_string()))?;
    register_remote_window_cleanup(&app, &stash_window, remote_window_id.as_deref());
    post_window_setup(&stash_window);

    Ok(())
}

#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn open_push_window(
    app: AppHandle,
    window: tauri::WebviewWindow,
    db: tauri::State<'_, AppDatabase>,
    folder_id: i32,
    locale: Option<crate::models::system::AppLocale>,
    remote_connection_id: Option<i32>,
) -> Result<(), AppCommandError> {
    let label = match remote_connection_id {
        Some(remote_id) => format!("remote-push-{remote_id}-{folder_id}"),
        None => format!("push-{folder_id}"),
    };

    if let Some(existing) = app.get_webview_window(&label) {
        post_window_setup(&existing);
        let _ = existing.unminimize();
        existing
            .set_focus()
            .map_err(|e| AppCommandError::window("Failed to focus push window", e.to_string()))?;
        return Ok(());
    }

    let titles = resolve_window_titles(&db.conn, locale).await;
    let window_title = if remote_connection_id.is_some() {
        titles.push.to_string()
    } else {
        let folder = crate::db::service::folder_service::get_folder_by_id(&db.conn, folder_id)
            .await
            .map_err(AppCommandError::from)?
            .ok_or_else(|| {
                AppCommandError::not_found(format!("Folder {folder_id} not found"))
                    .with_detail(format!("folder_id={folder_id}"))
            })?;
        format!("{} - {}", titles.push, folder.name)
    };
    let (url_str, remote_window_id) =
        route_with_new_remote_window(format!("push?folderId={folder_id}"), remote_connection_id);
    let url = WebviewUrl::App(url_str.into());
    let builder = WebviewWindowBuilder::new(&app, &label, url)
        .title(window_title)
        .inner_size(1100.0, 700.0)
        .min_inner_size(800.0, 500.0)
        .center();
    let builder = builder.parent(&window).map_err(|e| {
        AppCommandError::window("Failed to attach push window to parent", e.to_string())
    })?;
    let push_window = apply_platform_window_style(builder)
        .build()
        .map_err(|e| AppCommandError::window("Failed to open push window", e.to_string()))?;
    register_remote_window_cleanup(&app, &push_window, remote_window_id.as_deref());
    post_window_setup(&push_window);

    Ok(())
}

/// Bring the source workspace to the foreground and ask it to focus a specific
/// conversation. Uses an event (not a URL reload) so the in-memory tab/session
/// state survives — `ConversationFocusBridge` in the main window calls `openTab`.
#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn focus_conversation(
    app: AppHandle,
    window: tauri::WebviewWindow,
    folder_id: i32,
    conversation_id: i32,
    agent: String,
) -> Result<(), AppCommandError> {
    use tauri::Emitter;
    let target_label = window
        .label()
        .strip_prefix("remote-settings-")
        .map(|id| format!("remote-workspace-{id}"))
        .unwrap_or_else(|| "main".to_string());
    let target = app
        .get_webview_window(&target_label)
        .ok_or_else(|| AppCommandError::not_found("Conversation workspace window not found"))?;
    restore_main_window(&target);
    let payload = serde_json::json!({
        "folderId": folder_id,
        "conversationId": conversation_id,
        "agent": agent,
    });
    app.emit_to(&target_label, "workspace://focus-conversation", payload)
        .map_err(|e| AppCommandError::window("Failed to signal workspace window", e.to_string()))?;
    tracing::info!(
        source_window = window.label(),
        target_window = target_label,
        folder_id,
        conversation_id,
        agent,
        "[window] conversation focus requested"
    );
    Ok(())
}

/// Store the current zoom level and persist it to DB so the next launch
/// creates windows with the correct traffic-light position.
/// Existing windows are NOT repositioned at runtime.
#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn update_traffic_light_position(
    app: AppHandle,
    db: tauri::State<'_, AppDatabase>,
    zoom: f64,
) -> Result<(), AppCommandError> {
    let clamped = zoom.clamp(50.0, 300.0) as u32;

    #[cfg(target_os = "macos")]
    CURRENT_ZOOM.store(clamped, AtomicOrdering::Relaxed);

    // Persist to DB so the next launch reads the correct value.
    let _ =
        app_metadata_service::upsert_value(&db.conn, ZOOM_LEVEL_DB_KEY, &clamped.to_string()).await;

    let _ = app;
    Ok(())
}

/// Persist the user's appearance mode ("dark" / "light" / "system") to DB
/// and update the in-memory cache so that subsequent window creations use the
/// correct native background color.
#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn update_appearance_mode(
    db: tauri::State<'_, AppDatabase>,
    mode: String,
) -> Result<(), AppCommandError> {
    CACHED_APPEARANCE_MODE.store(mode_from_str(&mode), AtomicOrdering::Relaxed);

    let _ = app_metadata_service::upsert_value(&db.conn, APPEARANCE_MODE_DB_KEY, &mode).await;

    Ok(())
}

// ─── System tray icon ──────────────────────────────────────────────────

/// Monochrome template image for the macOS menu bar. AppKit treats an
/// `NSImage` with `isTemplate = true` as a mask: only the alpha channel
/// matters and the system tints it to match the menu-bar appearance
/// (light, dark, accent). The colored window icon won't get this
/// treatment and looks out of place next to other system icons.
#[cfg(all(feature = "tauri-runtime", target_os = "macos"))]
const MACOS_TRAY_TEMPLATE_PNG: &[u8] = include_bytes!("../../icons/tray-icon-template.png");

#[cfg(all(feature = "tauri-runtime", target_os = "macos"))]
fn load_macos_tray_icon() -> Result<(tauri::image::Image<'static>, bool), String> {
    let custom_logo = crate::brand::logo()
        .filter(|_| crate::brand::id() != "iyw");
    let decoded = image::load_from_memory(custom_logo.unwrap_or(MACOS_TRAY_TEMPLATE_PNG))
        .map_err(|e| format!("decode tray template png: {e}"))?
        .to_rgba8();
    let (w, h) = (decoded.width(), decoded.height());
    Ok((tauri::image::Image::new_owned(decoded.into_raw(), w, h), custom_logo.is_none()))
}

/// Stable id namespace for tray menu items. Routed through the app-wide
/// `on_menu_event` handler in `lib.rs`.
pub const TRAY_MENU_ID_PREFIX: &str = "tray:";
pub const TRAY_ACTION_EVENT: &str = "workspace://tray-action";
pub const TRAY_MENU_ID_SHOW: &str = "tray:show";
pub const TRAY_MENU_ID_OPEN: &str = TRAY_MENU_ID_SHOW;
pub const TRAY_MENU_ID_NEW: &str = "tray:new";
pub const TRAY_MENU_ID_RECENT_PREFIX: &str = "tray:recent:";
pub const TRAY_MENU_ID_RECENT_EMPTY: &str = "tray:recent:none";
pub const TRAY_MENU_ID_SETTINGS: &str = "tray:settings";
pub const TRAY_MENU_ID_UPDATE: &str = "tray:update";
pub const TRAY_MENU_ID_QUIT: &str = "tray:quit";
pub const TRAY_ICON_ID: &str = "iyw-claw-tray";

/// True after `install_tray_icon` returns `Ok`. The hide-on-close path
/// in `lib.rs` consults this so we don't strand the user on systems
/// where the tray failed to install (Windows tray refused, etc.). On
/// Linux this is necessary-but-not-sufficient: the StatusNotifierWatcher
/// may be missing and the icon invisible even when build() returns Ok,
/// which is why `can_hide_to_tray()` reports false on Linux regardless.
#[cfg(feature = "tauri-runtime")]
static TRAY_AVAILABLE: AtomicBool = AtomicBool::new(false);
#[cfg(feature = "tauri-runtime")]
static MAIN_WINDOW_SHOW_PENDING: AtomicBool = AtomicBool::new(false);

/// Whether hide-on-close is safe on this platform/session. When false,
/// the close handler in `lib.rs` forces a real app exit instead — both
/// `hide()` and `minimize()` would leave aux windows (settings)
/// running without a recoverable workspace.
#[cfg(feature = "tauri-runtime")]
pub fn can_hide_to_tray() -> bool {
    // Linux: even with a successfully installed tray icon, modern GNOME
    // (45+) defaults ship without a StatusNotifierWatcher and the icon
    // is silently invisible. Refusing here forces the close to pass
    // through to a real exit on Linux — preferable to a phantom process
    // with no UI surface.
    if cfg!(target_os = "linux") {
        return false;
    }
    TRAY_AVAILABLE.load(AtomicOrdering::Relaxed)
}

/// Bring the hidden / minimized main workspace window back to the
/// foreground. Used by:
///   * single-instance plugin (second launch)
///   * tray icon left-click and "Show Workspace" menu item
///   * macOS dock-icon reopen
#[cfg(feature = "tauri-runtime")]
pub fn show_main_window(app: &AppHandle) {
    if let Some(main) = app.get_webview_window("main") {
        MAIN_WINDOW_SHOW_PENDING.store(false, AtomicOrdering::Release);
        restore_main_window(&main);
        return;
    }

    MAIN_WINDOW_SHOW_PENDING.store(true, AtomicOrdering::Release);
    tracing::info!("[window] main workspace show deferred until window creation");
    if let Some(main) = app.get_webview_window("main") {
        if MAIN_WINDOW_SHOW_PENDING.swap(false, AtomicOrdering::AcqRel) {
            restore_main_window(&main);
        }
    }
}

#[cfg(feature = "tauri-runtime")]
pub fn consume_pending_main_window_show(app: &AppHandle) {
    if !MAIN_WINDOW_SHOW_PENDING.swap(false, AtomicOrdering::AcqRel) {
        return;
    }
    if let Some(main) = app.get_webview_window("main") {
        tracing::info!("[window] restoring deferred main workspace show request");
        restore_main_window(&main);
    } else {
        MAIN_WINDOW_SHOW_PENDING.store(true, AtomicOrdering::Release);
        tracing::warn!("[window] deferred main workspace show remains pending");
    }
}

#[cfg(feature = "tauri-runtime")]
fn restore_main_window(main: &tauri::WebviewWindow) {
    crate::webview_memory::resume_before_show(main);
    #[cfg(target_os = "windows")]
    if main.label() == "main" {
        return workspace::activate(main);
    }
    for (operation, result) in [
        ("unminimize", main.unminimize()),
        ("show", main.show()),
        ("focus", main.set_focus()),
    ] {
        if let Err(error) = result {
            tracing::warn!(
                window_label = main.label(),
                operation,
                error = %error,
                "[window] failed to restore main workspace"
            );
        }
    }
}

#[cfg(feature = "tauri-runtime")]
struct TrayLabels {
    status: &'static str,
    show_workspace: &'static str,
    new_conversation: &'static str,
    recent_projects: &'static str,
    no_recent_projects: &'static str,
    settings: &'static str,
    check_update: &'static str,
    quit: &'static str,
}

#[cfg(feature = "tauri-runtime")]
fn tray_labels_for(locale: crate::models::system::AppLocale) -> TrayLabels {
    use crate::models::system::AppLocale;
    match locale {
        AppLocale::ZhCn => TrayLabels {
            status: "原助理 · 后台运行中",
            show_workspace: "打开工作台",
            new_conversation: "新建对话",
            recent_projects: "最近项目",
            no_recent_projects: "暂无最近项目",
            settings: "设置",
            check_update: "检查更新",
            quit: "退出原助理",
        },
        AppLocale::En => TrayLabels {
            status: "原助理 · Background",
            show_workspace: "Open Workspace",
            new_conversation: "New Conversation",
            recent_projects: "Recent Projects",
            no_recent_projects: "No recent projects",
            settings: "Settings",
            check_update: "Check for Updates",
            quit: "Quit 原助理",
        },
    }
}

#[cfg(feature = "tauri-runtime")]
fn tray_menu_item(
    app: &AppHandle,
    id: &str,
    text: &str,
    enabled: bool,
) -> tauri::Result<tauri::menu::MenuItem<tauri::Wry>> {
    let text = text.replace("原助理", crate::brand::name());
    tauri::menu::MenuItem::with_id(app, id, text, enabled, None::<&str>)
}

#[cfg(feature = "tauri-runtime")]
fn build_recent_projects_menu(
    app: &AppHandle,
    labels: &TrayLabels,
    recent_projects: &[FolderHistoryEntry],
) -> tauri::Result<tauri::menu::Submenu<tauri::Wry>> {
    use tauri::menu::SubmenuBuilder;

    const RECENT_PROJECT_LIMIT: usize = 5;
    let mut builder = SubmenuBuilder::with_id(app, "tray:recent", labels.recent_projects);
    for project in recent_projects.iter().take(RECENT_PROJECT_LIMIT) {
        builder = builder.item(&tray_menu_icons::menu_item(
            app,
            &format!("{TRAY_MENU_ID_RECENT_PREFIX}{}", project.id),
            &project.name,
        )?);
    }
    if recent_projects.is_empty() {
        builder = builder.item(&tray_menu_item(
            app,
            TRAY_MENU_ID_RECENT_EMPTY,
            labels.no_recent_projects,
            false,
        )?);
    }
    builder.build()
}

#[cfg(feature = "tauri-runtime")]
fn build_tray_menu(
    app: &AppHandle,
    locale: crate::models::system::AppLocale,
    recent_projects: &[FolderHistoryEntry],
) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{MenuBuilder, PredefinedMenuItem};

    let labels = tray_labels_for(locale);
    let open_item = tray_menu_icons::menu_item(app, TRAY_MENU_ID_OPEN, labels.show_workspace)?;
    let new_item = tray_menu_icons::menu_item(app, TRAY_MENU_ID_NEW, labels.new_conversation)?;
    let recent_menu = build_recent_projects_menu(app, &labels, recent_projects)?;
    let separator_two = PredefinedMenuItem::separator(app)?;
    let separator_three = PredefinedMenuItem::separator(app)?;
    let settings_item = tray_menu_icons::menu_item(app, TRAY_MENU_ID_SETTINGS, labels.settings)?;
    let update_item = tray_menu_icons::menu_item(app, TRAY_MENU_ID_UPDATE, labels.check_update)?;
    let quit_item = tray_menu_icons::menu_item(app, TRAY_MENU_ID_QUIT, labels.quit)?;

    let mut menu = MenuBuilder::new(app).item(&open_item);
    if crate::brand::policy::visible("conversations.new") {
        menu = menu.item(&new_item);
    }
    if crate::brand::policy::visible("tray.recent") {
        menu = menu.item(&recent_menu);
    }
    let settings = crate::brand::policy::visible("settings");
    let updates = crate::brand::policy::visible("updates");
    if settings || updates { menu = menu.item(&separator_two); }
    if settings { menu = menu.item(&settings_item); }
    if updates { menu = menu.item(&update_item); }
    menu.items(&[&separator_three, &quit_item]).build()
}

/// Install the system tray icon and its right-click menu. Left-click
/// (Linux/Windows) and dock-style activation behaviors map to
/// `show_main_window`. Menu wiring lives in the app-wide
/// `on_menu_event` callback in `lib.rs`.
#[cfg(feature = "tauri-runtime")]
pub fn install_tray_icon(
    app: &AppHandle,
    locale: crate::models::system::AppLocale,
    recent_projects: &[FolderHistoryEntry],
) -> tauri::Result<()> {
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let menu = build_tray_menu(app, locale, recent_projects)?;
    let tooltip = tray_labels_for(locale).status.replace("原助理", crate::brand::name());

    let mut builder = TrayIconBuilder::with_id(TRAY_ICON_ID)
        .tooltip(tooltip)
        .menu(&menu)
        // `false` is required for `on_tray_icon_event::Click` to fire on
        // every platform we ship: the default `true` causes the OS to
        // consume left-click to pop the menu (notably on macOS — see
        // tauri-apps/tauri#11413). Right-click still shows the menu
        // because that's the OS's job, not ours.
        .show_menu_on_left_click(false);

    // macOS menu bar expects a monochrome template image that adapts to
    // light/dark mode and the user's accent settings. Other platforms
    // (Windows tray, Linux indicators) want the regular colored icon.
    #[cfg(target_os = "macos")]
    {
        match load_macos_tray_icon() {
            Ok((icon, template)) => {
                builder = builder.icon(icon).icon_as_template(template);
            }
            Err(err) => {
                tracing::warn!("[Tray] failed to load template icon, falling back: {err}");
                if let Some(icon) = app.default_window_icon() {
                    builder = builder.icon(icon.clone());
                }
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
    }

    builder
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    TRAY_AVAILABLE.store(true, AtomicOrdering::Relaxed);
    TRAY_LOCALE_ZH_CN.store(
        locale == crate::models::system::AppLocale::ZhCn,
        AtomicOrdering::Relaxed,
    );
    Ok(())
}

/// Rebuild the tray menu in the supplied locale and swap it onto the
/// existing tray icon. No-op if the tray hasn't been installed yet
/// (e.g. the language change races setup, or the platform refused the
/// initial install).
#[cfg(feature = "tauri-runtime")]
pub fn refresh_tray_menu(
    app: &AppHandle,
    locale: crate::models::system::AppLocale,
    recent_projects: &[FolderHistoryEntry],
) -> tauri::Result<()> {
    let Some(tray) = app.tray_by_id(TRAY_ICON_ID) else {
        return Ok(());
    };

    let menu = build_tray_menu(app, locale, recent_projects)?;

    tray.set_menu(Some(menu))?;
    tray.set_tooltip(Some(tray_labels_for(locale).status.replace("原助理", crate::brand::name())))?;
    Ok(())
}

#[cfg(feature = "tauri-runtime")]
async fn load_recent_tray_projects(
    db: &AppDatabase,
) -> Result<Vec<FolderHistoryEntry>, AppCommandError> {
    crate::db::service::folder_service::list_folders(&db.conn)
        .await
        .map_err(AppCommandError::from)
}

/// Refresh the native menu after a folder is opened or renamed. The menu reads
/// the same recent-folder history as the folder picker and keeps five entries.
#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn refresh_tray_menu_command(
    app: AppHandle,
    db: tauri::State<'_, AppDatabase>,
) -> Result<(), AppCommandError> {
    let recent_projects = load_recent_tray_projects(&db).await?;
    let locale = current_tray_locale();
    refresh_tray_menu(&app, locale, &recent_projects)
        .map_err(|e| AppCommandError::window("Failed to refresh tray menu", e.to_string()))
}

/// Push the current effective UI locale to the system tray. Called by
/// the i18n provider whenever the resolved app locale changes — covers
/// both manual selection and OS-driven changes in system mode.
#[cfg(feature = "tauri-runtime")]
#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn set_tray_locale(
    app: AppHandle,
    db: tauri::State<'_, AppDatabase>,
    locale: crate::models::system::AppLocale,
) -> Result<(), AppCommandError> {
    TRAY_LOCALE_ZH_CN.store(
        locale == crate::models::system::AppLocale::ZhCn,
        AtomicOrdering::Relaxed,
    );
    let recent_projects = load_recent_tray_projects(&db).await?;
    refresh_tray_menu(&app, current_tray_locale(), &recent_projects)
        .map_err(|e| AppCommandError::window("Failed to refresh tray menu", e.to_string()))
}

#[cfg(feature = "tauri-runtime")]
fn current_tray_locale() -> crate::models::system::AppLocale {
    if TRAY_LOCALE_ZH_CN.load(AtomicOrdering::Relaxed) {
        crate::models::system::AppLocale::ZhCn
    } else {
        crate::models::system::AppLocale::En
    }
}
