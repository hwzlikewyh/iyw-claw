use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::process::Command;

use super::error::{BrowserError, BrowserErrorCode};
use super::process::configure_hidden_process;
use super::types::BROWSER_SIDECAR_VERSION;

pub const AGENT_BROWSER_VERSION: &str = BROWSER_SIDECAR_VERSION;
const VERIFY_TIMEOUT: Duration = Duration::from_secs(5);

pub fn sidecar_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(override_path) = std::env::var_os("IYW_CLAW_AGENT_BROWSER_PATH") {
        candidates.push(PathBuf::from(override_path));
    }
    if let Some(managed) = crate::managed_environment::entrypoint("agent-browser", "agent-browser")
    {
        candidates.push(managed);
    }
    if cfg!(debug_assertions) {
        if let Some(override_path) = std::env::var_os("IYW_CLAW_AGENT_BROWSER_PATH") {
            candidates.push(PathBuf::from(override_path));
        }
        candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "binaries/agent-browser-{}{}",
            env!("IYW_CLAW_TARGET_TRIPLE"),
            std::env::consts::EXE_SUFFIX
        )));
    }
    candidates.dedup();
    candidates
}

pub async fn verify_sidecar() -> Result<(PathBuf, String), BrowserError> {
    let path = sidecar_candidates()
        .into_iter()
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| {
            BrowserError::new(
                BrowserErrorCode::BrowserSidecarMissing,
                "The bundled browser controller is missing",
            )
        })?;
    let version = verify_version(&path).await?;
    Ok((path, version))
}

async fn verify_version(path: &Path) -> Result<String, BrowserError> {
    let mut command = Command::new(path);
    command.arg("--version");
    configure_hidden_process(&mut command);
    let output = tokio::time::timeout(VERIFY_TIMEOUT, command.output())
        .await
        .map_err(|_| integrity_error())?
        .map_err(|_| integrity_error())?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        return Err(integrity_error());
    }
    let version = stdout
        .split_whitespace()
        .last()
        .ok_or_else(integrity_error)?;
    if version == AGENT_BROWSER_VERSION {
        return Ok(version.into());
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    if compatible_distribution(path, version) {
        return Ok(version.into());
    }
    tracing::warn!(
        target: "iyw_claw_browser",
        expected_version = AGENT_BROWSER_VERSION,
        managed_version = ?crate::managed_environment::component_version("agent-browser"),
        "browser controller version does not match the supported distribution"
    );
    Err(BrowserError::new(
        BrowserErrorCode::BrowserSidecarIntegrityFailed,
        "浏览器控制器与当前应用版本不匹配，请检查受管组件或更新应用。",
    ))
}

// Windows 稳定通道在 GPUI 0.1.444 至 0.1.449 仍分发 0.38.1。
// 受管入口核对应用、平台、文件长度和摘要。
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn compatible_distribution(path: &Path, version: &str) -> bool {
    const PREVIOUS: &str = "0.38.1";
    #[cfg(all(feature = "server-runtime", not(feature = "tauri-runtime")))]
    if !super::gpui_host::available() {
        return false;
    }
    let app = env!("CARGO_PKG_VERSION");
    let supported = matches!(app, "0.1.440" | "0.1.441")
        || (matches!(app, "0.1.444" | "0.1.445" | "0.1.446" | "0.1.447" | "0.1.448" | "0.1.449")
            && cfg!(all(feature = "server-runtime", not(feature = "tauri-runtime"))));
    supported && version == PREVIOUS
        && std::env::var_os("IYW_CLAW_AGENT_BROWSER_PATH").is_none()
        && crate::managed_environment::component_version("agent-browser").as_deref()
            == Some(PREVIOUS)
        && crate::managed_environment::entrypoint("agent-browser", "agent-browser").as_deref()
            == Some(path)
}

fn integrity_error() -> BrowserError {
    BrowserError::new(
        BrowserErrorCode::BrowserSidecarIntegrityFailed,
        "浏览器控制器校验失败，请检查并修复完整内核。",
    )
}
