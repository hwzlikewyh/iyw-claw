use std::{path::Path, time::Duration};
use tokio::process::{Child, Command};

const CAPABILITY_TIMEOUT: Duration = Duration::from_secs(15);
const HANDOFF_TIMEOUT: Duration = Duration::from_secs(20 * 60);
pub(super) const HANDOFF_POLL: Duration = Duration::from_millis(250);

pub(super) async fn capabilities(path: &Path, direct: bool) -> Result<serde_json::Value, String> {
    let output = tokio::time::timeout(
        CAPABILITY_TIMEOUT,
        crate::process::tokio_command(path)
            .arg("--capabilities")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| "Installer capability check timed out")?
    .map_err(|e| e.to_string())?;
    let value: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| "Installer does not support direct payload deployment")?;
    if !output.status.success() || value["protocol"] != 2 {
        return Err("Installer protocol mismatch".into());
    }
    if crate::brand::id() != "iyw" && value["runtime_branding"] != 1 {
        return Err("更新向导版本过旧，无法保留当前品牌配置，请更新安装向导".into());
    }
    let supported = if direct {
        value["payload"] == "app_payload_zip"
            && value["target"] == "windows"
            && value["arch"] == "x86_64"
    } else {
        let (target, arch) = super::direct_payload::platform();
        let platform = format!("{target}/{arch}");
        value["nsis_targets"].as_array().is_some_and(|targets| {
            targets
                .iter()
                .any(|v| v.as_str() == Some(platform.as_str()))
        })
    };
    if !supported {
        return Err("Installer does not support this update package and platform".into());
    }
    Ok(value)
}

pub(super) async fn wait_ready(child: &mut Child, ready: &Path) -> Result<(), String> {
    let deadline = tokio::time::Instant::now() + HANDOFF_TIMEOUT;
    while tokio::time::Instant::now() < deadline {
        if tokio::fs::metadata(ready)
            .await
            .is_ok_and(|m| m.len() < 64 * 1024)
        {
            if let Ok(bytes) = tokio::fs::read(ready).await {
                let value = serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or_default();
                if value["protocol"] == 2
                    && value["error_pid"].as_u64() == child.id().map(u64::from)
                {
                    if let Some(error) = value["error"].as_str() {
                        return Err(error.into());
                    }
                }
                if value["protocol"] == 2 && value["pid"].as_u64() == child.id().map(u64::from) {
                    return Ok(());
                }
            }
        }
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Err("Installer exited before accepting the update".into());
        }
        tokio::time::sleep(HANDOFF_POLL).await;
    }
    Err("Installer preparation timed out; current application remains running".into())
}

pub(super) fn spawn_installer(
    command: &mut Command,
    ready: &Path,
    kill_on_drop: bool,
) -> Result<Child, String> {
    command
        .arg("--update-parent-pid")
        .arg(std::process::id().to_string())
        .arg("--update-ready-file")
        .arg(ready)
        .kill_on_drop(kill_on_drop)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    command.spawn().map_err(|e| e.to_string())
}
