#[cfg(feature = "tauri-runtime")]
use super::{desktop::Task, direct_payload};
use super::{direct_trust, download_policy, release, verify};
use std::{
    fs::File,
    io::Seek,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
#[cfg(feature = "tauri-runtime")]
use tauri::Manager;
#[cfg(feature = "tauri-runtime")]
use tauri_plugin_updater::Update;
use tokio::io::AsyncWriteExt;
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

pub struct Installer {
    pub path: PathBuf,
    // 保持禁止写入/删除的句柄，覆盖验签、能力检查和启动交接。
    _lock: File,
}

const BUFFER_BYTES: usize = 128 * 1024;

async fn response(
    conn: &sea_orm::DatabaseConnection,
    metadata: &release::DirectArtifact,
) -> Result<reqwest::Response, String> {
    let client = reqwest::Client::builder()
        .timeout(download_policy::TOTAL_TIMEOUT)
        .connect_timeout(download_policy::CONNECT_TIMEOUT)
        .read_timeout(download_policy::READ_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let token = crate::commands::iyw_account::iyw_account_access_token_core(conn)
        .await
        .map_err(|e| e.to_string())?;
    let mut request = client.get(&metadata.url);
    if let Some(token) = token {
        request = request.header("token", token.expose());
    }
    let response = request
        .send()
        .await
        .map_err(|_| "Installer request failed")?;
    if !response.status().is_redirection() {
        return Ok(response);
    }
    let location = response
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .ok_or("Missing installer object URL")?;
    let url = reqwest::Url::parse(location).map_err(|_| "Invalid installer object URL")?;
    let host = url.host_str().unwrap_or("");
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || !(host == "vol-ai.iywtu.com"
            || (host.ends_with(".volces.com") && host.contains(".tos-")))
    {
        return Err("Untrusted installer object URL".into());
    }
    // 下游鉴权只送给 Fusion，不能随重定向透传。
    client
        .get(url)
        .send()
        .await
        .map_err(|_| "Installer object download failed".into())
}

pub(super) async fn download(
    conn: &sea_orm::DatabaseConnection,
    (artifact, path): (&release::DirectArtifact, &Path),
    mut progress: impl FnMut(u64) + Send,
) -> Result<(), String> {
    let mut response = response(conn, artifact).await?;
    if !response.status().is_success()
        || response
            .content_length()
            .is_some_and(|n| n != artifact.size)
    {
        return Err("更新包下载响应无效".into());
    }
    let temporary = tempfile::NamedTempFile::new_in(path.parent().ok_or("更新缓存目录无效")?)
        .map_err(|e| e.to_string())?;
    let (file, temporary) = temporary.into_parts();
    let mut writer =
        tokio::io::BufWriter::with_capacity(BUFFER_BYTES, tokio::fs::File::from_std(file));
    let mut received = 0;
    while let Some(chunk) = response.chunk().await.map_err(|_| "更新包下载中断")? {
        received += chunk.len() as u64;
        if received > artifact.size {
            return Err("更新包超过声明大小".into());
        }
        writer.write_all(&chunk).await.map_err(|e| e.to_string())?;
        progress(received);
    }
    if received != artifact.size {
        return Err("更新包下载不完整".into());
    }
    writer.flush().await.map_err(|e| e.to_string())?;
    writer
        .get_ref()
        .sync_all()
        .await
        .map_err(|e| e.to_string())?;
    persist_verified(
        writer.into_inner().into_std().await,
        (temporary, path),
        artifact,
    )
    .await
}

async fn persist_verified(
    mut file: File,
    (temporary, path): (tempfile::TempPath, &Path),
    artifact: &release::DirectArtifact,
) -> Result<(), String> {
    let artifact = artifact.clone();
    let path_owned = path.to_owned();
    tokio::task::spawn_blocking(move || {
        file.rewind().map_err(|e| e.to_string())?;
        verify::verify_file(&mut file, &artifact)?;
        drop(file);
        temporary
            .persist(path_owned)
            .map_err(|e| e.error.to_string())?;
        Ok::<_, String>(())
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(())
}

pub(super) fn open_verified(
    path: &Path,
    metadata: &release::DirectArtifact,
) -> Result<File, String> {
    let mut file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .map_err(|e| e.to_string())?;
    verify::verify_file(&mut file, metadata)?;
    Ok(file)
}

fn seal(path: PathBuf, metadata: release::DirectArtifact) -> Result<Installer, String> {
    let file = open_verified(&path, &metadata)?;
    direct_trust::verify(&path, &file)?;
    Ok(Installer { path, _lock: file })
}

fn installed_candidates(metadata: &release::DirectArtifact) -> Vec<PathBuf> {
    let Some(root) = std::env::current_exe()
        .ok()
        .and_then(|path| crate::desktop_bootstrap::resolve_install_root(&path))
    else {
        return Vec::new();
    };
    let directory = root.join("installer");
    vec![
        directory.join(format!(
            "原助理安装向导-{}.exe",
            metadata.sha256.to_ascii_lowercase()
        )),
        directory.join("原助理安装向导.exe"),
    ]
}

fn installed(metadata: &release::DirectArtifact) -> Option<Installer> {
    for path in installed_candidates(metadata) {
        if !path.is_file() {
            continue;
        }
        match seal(path, metadata.clone()) {
            Ok(installer) => {
                tracing::info!(
                    installer_sha256 = %metadata.sha256,
                    "[app-update] reusing the verified installed installer"
                );
                return Some(installer);
            }
            Err(error) => tracing::warn!(
                error = %error,
                "[app-update] installed installer is unusable; falling back to download"
            ),
        }
    }
    None
}

#[cfg(feature = "tauri-runtime")]
pub(super) async fn prepare(task: &Task, update: &Update) -> Result<Installer, String> {
    let ext = release::extensions(update).map_err(|e| e.to_string())?;
    let metadata = ext.bootstrapper.ok_or("Installer metadata is missing")?;
    direct_payload::validate(
        &metadata,
        ext.release_id.as_deref().unwrap_or(""),
        "bootstrapper",
    )?;
    let limit = download_policy::installer_limit(ext.max_artifact_bytes)?;
    download_policy::validate_size(metadata.size, limit)?;
    let directory = task
        .app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("direct-installer");
    prepare_verified(&task.conn, (directory, metadata), |_| {}).await
}

pub(super) async fn prepare_verified(
    conn: &sea_orm::DatabaseConnection,
    (directory, metadata): (PathBuf, release::DirectArtifact),
    progress: impl FnMut(u64) + Send,
) -> Result<Installer, String> {
    let path = directory.join(format!("{}.exe", metadata.sha256.to_ascii_lowercase()));
    let remembered = metadata.clone();
    let cached = path.clone();
    let ready = tokio::task::spawn_blocking(move || {
        installed(&remembered).or_else(|| seal(cached, remembered).ok())
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Some(installer) = ready {
        return Ok(installer);
    }
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(|e| e.to_string())?;
    tokio::time::timeout(
        download_policy::TOTAL_TIMEOUT,
        download(conn, (&metadata, &path), progress),
    )
    .await
    .map_err(|_| "Installer download timed out")??;
    tokio::task::spawn_blocking(move || seal(path, metadata))
        .await
        .map_err(|e| e.to_string())?
}
