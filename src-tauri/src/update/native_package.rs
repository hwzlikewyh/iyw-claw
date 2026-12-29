//! 已签名 Windows 安装向导支持 GPUI 交接时，复用桌面发布载荷和父进程握手。
use super::{
    direct_installer, direct_payload, download_policy, installer_protocol, native::Release,
};
use crate::app_state::AppState;
use std::{
    fs::File,
    path::{Path, PathBuf},
};
type Artifact = super::release::DirectArtifact;

pub struct Prepared {
    wizard: direct_installer::Installer,
    package: Option<(PathBuf, File)>,
    release: Release,
}

impl Prepared {
    pub fn automatic(&self) -> bool {
        self.package.is_some()
    }
    pub fn wizard(&self) -> &Path {
        &self.wizard.path
    }
    pub fn matches(&self, release: &Release) -> bool {
        self.release.same_release(release)
    }
}

fn installed_root() -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?;
    let root = crate::desktop_bootstrap::resolve_install_root(&path)?;
    let app = root.join("app");
    (app.join("iyw-claw.exe").is_file() && app.join("start-workspace.ps1").is_file())
        .then_some(root)
}

pub async fn prepare(
    state: &AppState,
    (release, cache): (Release, PathBuf),
    mut progress: impl FnMut(u64, u64) + Send,
) -> Result<Prepared, String> {
    let installer = release.installer().ok_or("安装程序元数据无效")?.clone();
    let size = installer.size;
    let candidate = release
        .metadata
        .app_payload
        .as_ref()
        .filter(|_| installed_root().is_some());
    let total = size + candidate.map_or(0, |item| item.size);
    let wizard = direct_installer::prepare_verified(
        &state.db.conn,
        (cache.join("installer"), installer),
        |count| progress(count, total),
    )
    .await?;
    let direct = if candidate.is_some() {
        installer_protocol::capabilities(&wizard.path, true).await?["gpui_update_parent"] == 1
    } else {
        false
    };
    progress(size, if direct { total } else { size });
    // 老向导只允许原桌面进程发起自动退出，仍可由用户打开正常安装界面。
    let Some(artifact) = candidate.filter(|_| direct) else {
        return Ok(Prepared {
            wizard,
            package: None,
            release,
        });
    };
    let path = cache.join(format!("{}.package", artifact.sha256.to_ascii_lowercase()));
    let package = package_file(state, (artifact, &path), |received| {
        progress(size + received, total)
    })
    .await?;
    progress(total, total);
    Ok(Prepared {
        wizard,
        package: Some((path, package)),
        release,
    })
}

async fn package_file(
    state: &AppState,
    (artifact, path): (&Artifact, &Path),
    progress: impl FnMut(u64) + Send,
) -> Result<File, String> {
    let file = match verified(path, artifact).await {
        Ok(file) => file,
        Err(_) => {
            super::native_download::download(&state.db.conn, (artifact, path), progress).await?;
            verified(path, artifact).await?
        }
    };
    tokio::task::spawn_blocking(move || require_workspace(file))
        .await
        .map_err(|e| e.to_string())?
}

async fn verified(path: &Path, artifact: &Artifact) -> Result<File, String> {
    let path = path.to_owned();
    let artifact = artifact.clone();
    tokio::task::spawn_blocking(move || direct_installer::open_verified(&path, &artifact))
        .await
        .map_err(|e| e.to_string())?
}

// 普通桌面端与 GPUI 使用同一发布接口。只检查已验签归档的目录，不解压整包。
fn require_workspace(file: File) -> Result<File, String> {
    const REQUIRED: &[&str] = &[
        "payload-manifest.json",
        "app/iyw-claw.exe",
        "app/iyw-gpui-desktop.exe",
        "app/iyw-computer-helper.exe",
        "app/iyw-environment.exe",
        "app/start-workspace.ps1",
        "app/workspace-secret.ps1",
        "app/out/workspace.html",
        "app/out/workspace/panel.html",
        "app/out/native-market.html",
    ];
    let mut archive = zip::ZipArchive::new(&file).map_err(|e| e.to_string())?;
    for name in REQUIRED {
        let entry = archive.by_name(name).map_err(|_| "更新包缺少原生工作台")?;
        if !entry.is_file() || entry.size() == 0 {
            return Err("原生工作台文件无效".into());
        }
    }
    drop(archive);
    Ok(file)
}

pub struct Handoff {
    child: Option<tokio::process::Child>,
    _package: std::sync::Arc<Prepared>,
}

impl Handoff {
    // 已收到向导的就绪回执且主窗口通过最终复核后，才将更新交给向导。
    pub fn accept(mut self) {
        self.child.take();
    }
}

impl Drop for Handoff {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.start_kill();
        }
    }
}

pub async fn launch(
    prepared: std::sync::Arc<Prepared>,
    silent: bool,
    percent: u32,
) -> Result<Handoff, String> {
    let root = installed_root().ok_or("无法定位已安装的应用目录")?;
    let (path, _) = prepared.package.as_ref().ok_or("更新向导不支持自动重启")?;
    let release = &prepared.release;
    let artifact = release
        .metadata
        .app_payload
        .as_ref()
        .ok_or("缺少应用载荷")?;
    let id = release
        .metadata
        .release_id
        .as_deref()
        .ok_or("缺少发布标识")?;
    direct_payload::validate(artifact, id, "app_payload_zip")?;
    download_policy::validate_release(&release.metadata)?;
    let directory = tempfile::Builder::new()
        .prefix("iyw-update-handoff-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    let ready = directory.path().join("ready.json");
    let mut command = command(&prepared, (silent, percent), (&root, path))?;
    command.current_dir(prepared.wizard().parent().ok_or("安装向导目录无效")?);
    let _writer = tokio::time::timeout(
        installer_protocol::HANDOFF_TIMEOUT,
        crate::managed_environment::lock_writer(),
    )
    .await
    .map_err(|_| "运行环境仍在准备，请稍后重试。当前应用将保持运行。")?;
    let child = installer_protocol::spawn_installer(&mut command, &ready, false)?;
    let mut handoff = Handoff {
        child: Some(child),
        _package: prepared,
    };
    let child = handoff.child.as_mut().ok_or("安装向导未启动")?;
    installer_protocol::wait_ready(child, &ready).await?;
    directory.close().map_err(|e| e.to_string())?;
    Ok(handoff)
}

fn command(
    prepared: &Prepared,
    (silent, percent): (bool, u32),
    (root, path): (&Path, &Path),
) -> Result<tokio::process::Command, String> {
    let release = &prepared.release;
    let artifact = release
        .metadata
        .app_payload
        .as_ref()
        .ok_or("缺少应用载荷")?;
    let id = release
        .metadata
        .release_id
        .as_deref()
        .ok_or("缺少发布标识")?;
    let channel = release.metadata.channel.ok_or("缺少更新通道")?.as_str();
    let mut command = crate::process::tokio_command(prepared.wizard());
    command
        .arg(if silent {
            "--update-silent"
        } else {
            "--update-mode"
        })
        .env("IYW_UPDATE_DISPLAY_PERCENT", percent.min(50).to_string())
        .arg("--update-install-dir")
        .arg(root)
        .arg("--update-package-cache")
        .arg(path)
        .args([
            "--update-version",
            &release.version,
            "--update-url",
            &artifact.url,
            "--update-signature",
            &artifact.signature,
            "--update-package-kind",
            &artifact.package_kind,
            "--update-channel",
            channel,
            "--update-sha256",
            &artifact.sha256,
            "--update-release-id",
            id,
        ])
        .arg("--update-size")
        .arg(artifact.size.to_string());
    Ok(command)
}
