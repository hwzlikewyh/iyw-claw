use serde::Deserialize;
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    time::Duration,
};

pub(super) const BASE: &str = "https://gateway.iyw.cn/iyw-fusion-api";
const MANIFEST_LIMIT: u64 = 1024 * 1024;
pub(super) const INSTALLER_LIMIT: u64 = 32 * 1024 * 1024;

#[derive(Clone, Deserialize)]
pub(super) struct Artifact {
    pub schema_version: u8,
    pub package_kind: String,
    pub artifact_id: String,
    pub release_id: String,
    pub target: String,
    pub arch: String,
    pub url: String,
    pub signature: String,
    pub size: u64,
    pub sha256: String,
}
#[derive(Clone, Deserialize)]
pub(super) struct Release {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    pub release_id: String,
    pub channel: String,
    pub bootstrapper: Option<Artifact>,
    pub max_artifact_bytes: Option<u64>,
}
pub(super) fn current_version() -> String {
    let package: serde_json::Value =
        serde_json::from_str(include_str!("../../package.json")).expect("package metadata");
    package["version"].as_str().expect("package version").into()
}
pub(super) fn directory() -> Result<PathBuf, String> {
    let root = std::env::var_os("LOCALAPPDATA").ok_or("无法获取更新缓存目录")?;
    let path = PathBuf::from(root).join("iyw-claw-gpui-workspace/updates");
    fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    Ok(path)
}
fn installation_id() -> Result<String, String> {
    let path = directory()?.join("installation-id");
    match fs::read_to_string(&path) {
        Ok(id) => uuid::Uuid::parse_str(id.trim())
            .map(|v| v.to_string())
            .map_err(|_| "更新设备标识无效".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let id = uuid::Uuid::new_v4().to_string();
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut f) => {
                    f.write_all(id.as_bytes()).map_err(|e| e.to_string())?;
                    Ok(id)
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    fs::read_to_string(path).map_err(|e| e.to_string())
                }
                Err(e) => Err(e.to_string()),
            }
        }
        Err(e) => Err(e.to_string()),
    }
}
pub(super) fn client(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_recv_body(Some(Duration::from_secs(120)))
        .build()
        .into()
}
pub(super) fn check() -> Result<Option<Release>, String> {
    let target = if cfg!(target_os = "macos") {
        "darwin"
    } else {
        std::env::consts::OS
    };
    let arch = if cfg!(target_arch = "x86") {
        "i686"
    } else {
        std::env::consts::ARCH
    };
    let version = current_version();
    let endpoint=format!("{BASE}/app-updates/v1/tauri/check/{target}/{arch}/{version}?product=iyw-claw&runtime=desktop&channel=stable&reason=manual");
    let mut response = client(Duration::from_secs(20))
        .get(endpoint)
        .header("X-IYW-Installation-ID", installation_id()?)
        .call()
        .map_err(|_| "连接应用更新服务失败，请重试")?;
    if response.status().as_u16() == 204 {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(format!("更新检查失败，HTTP {}", response.status().as_u16()));
    }
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MANIFEST_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "读取更新信息失败")?;
    if bytes.len() as u64 > MANIFEST_LIMIT {
        return Err("更新信息过大".into());
    }
    let release: Release =
        serde_json::from_slice(&bytes).map_err(|_| "更新服务返回了无效的发布信息")?;
    let remote = semver::Version::parse(release.version.trim_start_matches('v'))
        .map_err(|_| "发布版本号无效")?;
    let local = semver::Version::parse(&version).map_err(|_| "当前版本号无效")?;
    if remote <= local {
        return Ok(None);
    }
    if release.channel != "stable" || release.release_id.is_empty() {
        return Err("更新通道或发布标识无效".into());
    }
    Ok(Some(release))
}
impl Release {
    pub(super) fn installer(&self) -> Result<&Artifact, String> {
        let artifact = self
            .bootstrapper
            .as_ref()
            .ok_or("此平台的更新安装程序尚未提供")?;
        let expected = format!(
            "{BASE}/app-updates/artifacts/{}/download",
            artifact.artifact_id
        );
        let limit = self
            .max_artifact_bytes
            .unwrap_or(INSTALLER_LIMIT)
            .min(INSTALLER_LIMIT);
        if artifact.schema_version != 1
            || artifact.package_kind != "bootstrapper"
            || artifact.release_id != self.release_id
            || artifact.target != std::env::consts::OS
            || artifact.arch != std::env::consts::ARCH
            || artifact.url != expected
            || artifact.artifact_id.is_empty()
            || !artifact.artifact_id.bytes().all(|c| c.is_ascii_digit())
            || artifact.size == 0
            || artifact.size > limit
            || artifact.sha256.len() != 64
            || !artifact.sha256.bytes().all(|c| c.is_ascii_hexdigit())
            || artifact.signature.is_empty()
        {
            return Err("更新安装程序元数据无效".into());
        }
        Ok(artifact)
    }
}
