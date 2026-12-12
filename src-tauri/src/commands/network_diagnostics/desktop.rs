//! 桌面重试面板专用的 Windows 当前用户网络快照。
#[tauri::command]
pub async fn inspect_desktop_network() -> Option<serde_json::Value> {
    #[cfg(windows)]
    {
        match windows_snapshot().await {
            Ok(snapshot) => Some(snapshot),
            Err(stage) => {
                tracing::warn!(stage, "Windows network settings check did not complete");
                Some(serde_json::json!({}))
            }
        }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
async fn windows_snapshot() -> Result<serde_json::Value, &'static str> {
    use std::{path::PathBuf, process::Stdio, time::Duration};

    const TIMEOUT: Duration = Duration::from_secs(5);
    const SCRIPT: &str = include_str!("desktop_network.ps1");
    let root = std::env::var_os("SystemRoot").ok_or("system_root")?;
    let program = PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut command = tokio::process::Command::new(program);
    crate::process::configure_tokio_command(&mut command);
    command
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            SCRIPT,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(TIMEOUT, command.output())
        .await
        .map_err(|_| "timeout")?
        .map_err(|_| "start")?;
    if !output.status.success() {
        return Err("process_exit");
    }
    serde_json::from_slice(&output.stdout).map_err(|_| "invalid_output")
}
