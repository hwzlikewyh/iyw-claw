use crate::app_error::AppCommandError;
use crate::commands::update_center::Target;
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::Command;

const CHECK_TIMEOUT: Duration = Duration::from_secs(100);
const UPDATE_TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(serde::Deserialize)]
pub(crate) struct Binding {
    pub id: String,
    pub version: String,
    pub update: bool,
    pub optional: bool,
    // 旧助手没有核对驱动归档，不能据此开放安装或预下载。
    #[serde(default)]
    pub compatible: bool,
    #[serde(default)]
    pub install: bool,
}

pub(super) fn command(helper: PathBuf, command: &str) -> Result<Command, String> {
    let mut process = crate::process::tokio_command(helper);
    let version = super::location::version()?;
    process.args([command, "--app-version", &version, "--json"]);
    Ok(process)
}

pub(crate) fn available() -> bool {
    super::environment_helper().is_some()
}

async fn run(name: &str, selection: Option<&Target>) -> Result<String, AppCommandError> {
    let helper =
        super::environment_helper().ok_or_else(|| AppCommandError::not_found("未安装环境助手"))?;
    let mut cmd = command(helper, name).map_err(AppCommandError::configuration_invalid)?;
    let timeout = if let Some(target) = selection {
        cmd.args(["--components", &target.id, "--expected", &target.version]);
        UPDATE_TIMEOUT
    } else {
        CHECK_TIMEOUT
    };
    cmd.kill_on_drop(true).stdin(std::process::Stdio::null());
    let output = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| AppCommandError::network("获取或安装环境更新超时"))?
        .map_err(|_| AppCommandError::io_error("无法运行环境助手"))?;
    if !output.status.success() {
        tracing::warn!(operation=name, status=?output.status.code(), "[update-center] environment helper failed");
        return Err(AppCommandError::task_execution_failed(
            "环境更新失败，请检查网络和当前系统的发布版本",
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(crate) async fn bindings() -> Result<Vec<Binding>, AppCommandError> {
    let output = run("check-updates", None).await?;
    output
        .lines()
        .find_map(|line| line.strip_prefix("IYW_UPDATES="))
        .and_then(|value| serde_json::from_str(value).ok())
        .ok_or_else(|| AppCommandError::configuration_invalid("环境助手未返回适用的组件清单"))
}

pub(crate) async fn update(target: &Target, prepare_only: bool) -> Result<(), AppCommandError> {
    let command = if prepare_only {
        "cache-update"
    } else {
        "apply-update"
    };
    run(command, Some(target)).await?;
    if !prepare_only {
        super::snapshot::clear();
        super::verification_cache::clear();
    }
    Ok(())
}
