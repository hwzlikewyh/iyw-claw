use super::release::{self, Artifact, Release};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

#[cfg(windows)]
#[path = "../../src-tauri/src/update/direct_trust.rs"]
mod publisher;
#[path = "../../src-tauri/src/update/verify.rs"]
mod signature;

pub(super) struct Installer {
    pub path: PathBuf,
    // 保持只读共享句柄，覆盖验证到用户打开安装程序的时间。
    _file: File,
}
fn validate(bytes: &[u8], artifact: &Artifact) -> Result<(), String> {
    if bytes.len() as u64 != artifact.size
        || format!("{:x}", Sha256::digest(bytes)) != artifact.sha256.to_ascii_lowercase()
    {
        return Err("安装程序的大小或 SHA-256 校验失败".into());
    }
    signature::verify_release_signature(bytes, &artifact.signature)
        .map_err(|_| "安装程序发布签名校验失败".into())
}
fn read(path: &Path, artifact: &Artifact) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() != artifact.size {
        return Err("缓存安装程序大小不匹配".into());
    }
    let mut bytes = Vec::new();
    file.take(artifact.size + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    validate(&bytes, artifact)?;
    Ok(bytes)
}
fn seal(path: PathBuf, artifact: &Artifact) -> Result<Installer, String> {
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ);
    }
    let mut file = options.open(&path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    (&mut file)
        .take(artifact.size + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    validate(&bytes, artifact)?;
    #[cfg(windows)]
    publisher::verify(&path, &file)?;
    Ok(Installer { path, _file: file })
}
fn response(artifact: &Artifact) -> Result<ureq::http::Response<ureq::Body>, String> {
    let client = release::client(Duration::from_secs(20 * 60));
    let response = client
        .get(&artifact.url)
        .call()
        .map_err(|_| "获取安装程序失败")?;
    if !response.status().is_redirection() {
        return Ok(response);
    }
    let location = response
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .ok_or("缺少安装程序下载地址")?;
    let url = url::Url::parse(location).map_err(|_| "安装程序下载地址无效")?;
    let host = url.host_str().unwrap_or("");
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || !(host == "vol-ai.iywtu.com"
            || (host.ends_with(".volces.com") && host.contains(".tos-")))
    {
        return Err("安装程序下载来源无效".into());
    }
    client
        .get(url.as_str())
        .call()
        .map_err(|_| "下载安装程序失败".into())
}
pub(super) fn prepare(release: &Release, progress: impl Fn(u64, u64)) -> Result<Installer, String> {
    let artifact = release.installer()?;
    let path = release::directory()?.join(format!("installer-{}.exe", artifact.sha256));
    if read(&path, artifact).is_ok() {
        return seal(path, artifact);
    }
    let mut response = response(artifact)?;
    if !response.status().is_success() {
        return Err(format!("下载失败，HTTP {}", response.status().as_u16()));
    }
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut reader = response.body_mut().as_reader();
    let mut last = 0;
    loop {
        let count = reader
            .read(&mut buffer)
            .map_err(|_| "安装程序下载中断，请重试")?;
        if count == 0 {
            break;
        }
        if bytes.len() as u64 + count as u64 > artifact.size {
            return Err("安装程序超过声明大小".into());
        }
        bytes.extend_from_slice(&buffer[..count]);
        let percent = bytes.len() as u64 * 100 / artifact.size;
        if percent != last {
            progress(bytes.len() as u64, artifact.size);
            last = percent;
        }
    }
    validate(&bytes, artifact)?;
    let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let save = fs::write(&temporary, bytes).and_then(|_| fs::rename(&temporary, &path));
    if let Err(e) = save {
        let _ = fs::remove_file(temporary);
        return Err(e.to_string());
    }
    seal(path, artifact)
}
