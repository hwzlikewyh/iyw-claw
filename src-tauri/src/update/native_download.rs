//! GPUI 将已签名的更新包流式写入临时文件，验签后再提交到缓存。
use super::{download_policy, release, verify};
use std::{fs::File, io::Seek, path::Path};
use tokio::io::AsyncWriteExt;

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
        || url.port().is_some()
        || url.fragment().is_some()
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
