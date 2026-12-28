use crate::service::{local, Service};
use iyw_claw_lib::update::{
    native,
    preferences::{self, UpdatePreferences, UpdatePreferencesPatch},
    promotion,
    release::CheckReason,
    release_history::{ReleaseHistory, ReleaseHistoryItem},
};
use std::{path::PathBuf, time::Duration};

pub(super) const CHECK_TIMEOUT: Duration = Duration::from_secs(45);
const HISTORY_COUNT: usize = 5;
pub(super) const AUTOMATIC_INTERVAL: Duration = Duration::from_secs(15 * 60);
const RELEASE_PAGE: &str = "https://github.com/hwzlikewyh/iyw-claw/releases/latest";

pub(crate) fn current_version() -> &'static str {
    static VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VERSION.get_or_init(|| {
        let package: serde_json::Value =
            serde_json::from_str(include_str!("../../package.json")).expect("package metadata");
        package["version"]
            .as_str()
            .expect("package version")
            .to_owned()
    })
}

pub(super) fn view_release(cx: &mut gpui_kit::App) {
    cx.open_url(RELEASE_PAGE);
}

pub(super) fn directory() -> Result<PathBuf, String> {
    let path = crate::preferences_root()
        .ok_or("无法获取更新缓存目录")?
        .join("updates");
    std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

fn legacy_preferences() -> Result<UpdatePreferences, String> {
    use std::{fs, io::Write};
    let path = directory()?.join("installation-id");
    if !path.exists() {
        let mut file = tempfile::NamedTempFile::new_in(directory()?).map_err(|e| e.to_string())?;
        write!(&mut file, "{}", uuid::Uuid::new_v4()).map_err(|e| e.to_string())?;
        match file.persist_noclobber(&path) {
            Ok(_) => {}
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.error.to_string()),
        }
    }
    let value = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let id = uuid::Uuid::parse_str(value.trim()).map_err(|_| "更新设备标识无效")?;
    Ok(UpdatePreferences {
        installation_id: id.to_string(),
        silent_auto_update: false,
        auto_check: false,
        ..Default::default()
    })
}

pub(super) fn query_preferences(reason: CheckReason) -> Result<(UpdatePreferences, bool), String> {
    if reason == CheckReason::Manual {
        return settings().map(|prefs| (prefs, false));
    }
    let host = local::current().ok_or("未连接本机服务")?;
    let state = host.state.clone();
    local::invoke(
        &host,
        ("get_app_update_preferences", CHECK_TIMEOUT),
        async move {
            let db = &state.db.conn;
            let (prefs, expired) = preferences::load_for_scheduler(db)
                .await
                .map_err(|e| e.to_string())?;
            let recent = prefs.checked_recently(AUTOMATIC_INTERVAL.as_secs() as i64);
            let skip = !prefs.auto_check || (recent && !expired);
            if skip {
                return Ok((prefs, true));
            }
            Ok((promotion::synchronize(db, prefs).await, false))
        },
    )
}

pub(crate) fn settings() -> Result<UpdatePreferences, String> {
    let Some(host) = local::current() else {
        return legacy_preferences();
    };
    let state = host.state.clone();
    local::invoke(
        &host,
        ("get_app_update_preferences", CHECK_TIMEOUT),
        async move { native::settings(&state).await },
    )
}

pub(crate) fn read_preference() -> Result<UpdatePreferences, String> {
    let host = local::current().ok_or("未连接本机服务")?;
    let state = host.state.clone();
    local::invoke(
        &host,
        ("get_app_update_preferences", CHECK_TIMEOUT),
        async move {
            preferences::load(&state.db.conn)
                .await
                .map_err(|e| e.to_string())
        },
    )
}

pub(crate) fn set_silent(enabled: bool) -> Result<UpdatePreferences, String> {
    let host = local::current().ok_or("请先启动新版工作台")?;
    let state = host.state.clone();
    local::invoke(
        &host,
        ("update_app_update_preferences", CHECK_TIMEOUT),
        async move {
            let patch = UpdatePreferencesPatch {
                silent_auto_update: Some(enabled),
                auto_check: None,
                auto_download: None,
                channel: None,
            };
            preferences::patch(&state.db.conn, patch)
                .await
                .map_err(|e| e.to_string())
        },
    )
}

pub(super) fn check(
    prefs: UpdatePreferences,
    reason: CheckReason,
) -> Result<Option<native::Release>, String> {
    if let Some(host) = local::current() {
        let state = host.state.clone();
        return local::invoke(&host, ("check_app_update", CHECK_TIMEOUT), async move {
            native::check(&state, &prefs, reason).await
        });
    }
    // 兼容仍在线的独立服务。此处只查桌面制品，避免误触发独立服务自更新。
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?
        .block_on(native::lookup(&prefs, reason))
}

pub(super) fn history(
    api: Option<Service>,
    channel: &'static str,
) -> Result<Vec<ReleaseHistoryItem>, String> {
    if let Some(host) = local::current() {
        return local::invoke(
            &host,
            ("get_app_release_history", CHECK_TIMEOUT),
            async move {
                let history = iyw_claw_lib::update::release_history::fetch(
                    channel,
                    iyw_claw_lib::brand::id(),
                )
                .await
                .map_err(|e| e.to_string())?;
                Ok(history.items.into_iter().take(HISTORY_COUNT).collect())
            },
        );
    }
    let mut history: ReleaseHistory = api.ok_or("未连接本机服务")?.call(
        "get_app_release_history",
        serde_json::json!({"channel":channel}),
    )?;
    history.items.truncate(HISTORY_COUNT);
    Ok(history.items)
}
