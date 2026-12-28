use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{LazyLock, RwLock},
    time::Duration,
};
#[cfg(feature = "tauri-runtime")]
use tauri::Emitter;

const POLICY_FILE: &str = "brand-policy.json";
const MAX_BYTES: usize = 32 * 1024;
static POLICY: LazyLock<RwLock<Option<Policy>>> = LazyLock::new(|| RwLock::new(load()));
static REFRESH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    brand_id: String,
    revision_id: String,
    hidden_features: Vec<String>,
}

impl Policy {
    fn revision(&self) -> Option<i64> {
        self.revision_id
            .parse::<i64>()
            .ok()
            .filter(|id| *id > 0 && id.to_string() == self.revision_id)
    }

    fn valid(&self) -> bool {
        self.brand_id == super::id()
            && self.revision().is_some()
            && self.hidden_features.iter().all(|key| {
                !key.is_empty()
                    && key.len() <= 64
                    && key.bytes().all(|b| {
                        b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-'
                    })
            })
    }
}

fn cache_path() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join(super::user_directory_name()).join(POLICY_FILE))
}

fn read(path: &Path) -> Option<Policy> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > MAX_BYTES {
        return None;
    }
    serde_json::from_slice::<Policy>(&bytes)
        .ok()
        .filter(Policy::valid)
}

fn load() -> Option<Policy> {
    let install = std::env::current_exe()
        .ok()
        .and_then(|exe| super::runtime::configuration_path(&exe))
        .map(|config| config.with_file_name(POLICY_FILE));
    [install, cache_path()]
        .into_iter()
        .flatten()
        .filter_map(|path| read(&path))
        .max_by_key(Policy::revision)
}

pub fn current() -> Option<Policy> {
    POLICY.read().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn visible(key: &str) -> bool {
    POLICY
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_none_or(|policy| !policy.hidden_features.iter().any(|hidden| hidden == key))
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub fn current_brand_policy() -> Option<Policy> {
    current()
}

fn persist(policy: &Policy) -> Result<(), String> {
    let path = cache_path().ok_or("品牌缓存目录不可用")?;
    let parent = path.parent().ok_or("品牌缓存路径无效")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut file, policy).map_err(|e| e.to_string())?;
    file.flush().map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Deserialize)]
struct Response {
    code: i32,
    data: serde_json::Value,
}

async fn fetch() -> Result<Policy, String> {
    let url = format!(
        "{}/app-updates/v1/brand-policy",
        crate::update::release::configured_base_url()
    );
    let mut response = reqwest::Client::new()
        .get(url)
        .query(&[("brandId", super::id())])
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if chunk.len() > MAX_BYTES - bytes.len() {
            return Err("品牌响应过大".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let envelope: Response = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if envelope.code != 1 {
        return Err("品牌配置服务未返回成功".into());
    }
    let policy: Policy = serde_json::from_value(envelope.data).map_err(|e| e.to_string())?;
    if !policy.valid() {
        return Err("品牌或修订无效".into());
    }
    Ok(policy)
}

// 仅在本次应用了更高修订时通知桌面界面。
pub async fn refresh() -> Result<Option<Policy>, String> {
    let _guard = REFRESH.lock().await;
    let policy = fetch().await?;
    if current().is_some_and(|old| old.revision() >= policy.revision()) {
        return Ok(None);
    }
    persist(&policy)?;
    *POLICY.write().unwrap_or_else(|e| e.into_inner()) = Some(policy.clone());
    tracing::info!(brand_id=%policy.brand_id, revision=%policy.revision_id, "desktop brand policy refreshed");
    Ok(Some(policy))
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn refresh_brand_policy(app: tauri::AppHandle) -> Result<Option<Policy>, String> {
    let Some(policy) = refresh().await? else {
        return Ok(current());
    };
    app.emit("brand-policy-changed", &policy)
        .map_err(|e| e.to_string())?;
    if let Some(db) = tauri::Manager::try_state::<crate::db::AppDatabase>(&app) {
        if let Err(error) = crate::commands::windows::refresh_tray_menu_command(app.clone(), db).await {
            tracing::warn!(%error, "failed to refresh branded tray menu");
        }
    }
    Ok(Some(policy))
}
