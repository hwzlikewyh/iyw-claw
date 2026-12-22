use std::time::Duration;

use axum::body::Bytes;
use futures_util::{stream, Stream};
use reqwest::{Client, StatusCode, Url};
use serde::Deserialize;

use super::{tos_signing::is_storage_host, upload_models::MAX_FILE_BYTES};
use crate::app_error::AppCommandError;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Download {
    pub scope: String,
    file_url: String,
    tos_url: String,
    file_size: u64,
}

// 对象存储地址来自文件列表。只访问已知的 HTTPS 存储域名，不转发登录凭据。
fn storage_url(raw: &str) -> Option<Url> {
    let mut url = Url::parse(raw.trim()).ok()?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !is_storage_host(url.host_str()?)
        || url.path() == "/"
    {
        return None;
    }
    url.set_fragment(None);
    Some(url)
}

impl Download {
    pub(super) fn sources(&self) -> Result<Vec<Url>, AppCommandError> {
        if self.file_size > MAX_FILE_BYTES {
            return Err(AppCommandError::invalid_input("文件超过知识库传输上限"));
        }
        let mut urls: Vec<_> = [&self.file_url, &self.tos_url]
            .into_iter()
            .filter_map(|raw| storage_url(raw))
            .collect();
        urls.dedup();
        if urls.is_empty() {
            return Err(AppCommandError::invalid_input(
                "文件没有可用的下载地址，请刷新目录后重试",
            ));
        }
        Ok(urls)
    }

    async fn open(&self) -> Result<reqwest::Response, AppCommandError> {
        let client = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(network_error)?;
        let mut last_error = AppCommandError::network("知识库文件暂不可用");
        for url in self.sources()? {
            match request(&client, url, self.file_size).await {
                Ok(response) => return Ok(response),
                Err(error) => {
                    tracing::warn!(code = ?error.code, reason = %error.message,
                        "[knowledge] download source unavailable");
                    last_error = error;
                }
            }
        }
        Err(last_error)
    }

    pub async fn stream(
        &self,
    ) -> Result<impl Stream<Item = Result<Bytes, AppCommandError>> + Send + 'static, AppCommandError>
    {
        let response = self.open().await?;
        let expected = self.file_size;
        tracing::debug!(expected, "[knowledge] file download started");
        Ok(stream::try_unfold(
            (response, 0u64),
            move |(mut response, total)| async move {
                let Some(chunk) = response.chunk().await.map_err(network_error)? else {
                    check_size(total, expected)?;
                    tracing::debug!(total, "[knowledge] file download received");
                    return Ok(None);
                };
                let received = total + chunk.len() as u64;
                if received > MAX_FILE_BYTES || (expected > 0 && received > expected) {
                    return Err(invalid_size(received, expected));
                }
                Ok(Some((chunk, (response, received))))
            },
        ))
    }
}

async fn request(
    client: &Client,
    url: Url,
    expected: u64,
) -> Result<reqwest::Response, AppCommandError> {
    let response = client
        .get(url)
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(network_error)?;
    if response.status() != StatusCode::OK {
        return Err(AppCommandError::network(format!(
            "文件下载失败（HTTP {}），请刷新目录后重试",
            response.status().as_u16()
        )));
    }
    if let Some(size) = response.content_length() {
        check_size(size, expected)?;
    }
    Ok(response)
}

fn check_size(size: u64, expected: u64) -> Result<(), AppCommandError> {
    if size == 0 || size > MAX_FILE_BYTES || (expected > 0 && size != expected) {
        return Err(invalid_size(size, expected));
    }
    Ok(())
}

fn invalid_size(size: u64, expected: u64) -> AppCommandError {
    tracing::warn!(size, expected, "[knowledge] download size mismatch");
    AppCommandError::network("文件大小异常，请刷新目录后重新下载")
}

fn network_error(error: reqwest::Error) -> AppCommandError {
    tracing::warn!(error = %error.without_url(), "[knowledge] file download failed");
    AppCommandError::network("文件下载中断，请检查网络后重试")
}

#[cfg(feature = "tauri-runtime")]
pub(super) async fn stage(
    input: &Download,
    target: &std::path::Path,
) -> Result<tempfile::TempPath, AppCommandError> {
    use futures_util::TryStreamExt;
    use tokio::io::AsyncWriteExt;

    let parent = target
        .parent()
        .filter(|path| path.is_absolute())
        .ok_or_else(|| AppCommandError::invalid_input("保存位置无效"))?;
    // 同目录暂存，下载失败或账号切换时自动清理，保留用户原来的文件。
    let (file, temporary) = tempfile::NamedTempFile::new_in(parent)
        .map_err(AppCommandError::io)?
        .into_parts();
    let mut file = tokio::fs::File::from_std(file);
    let stream = input.stream().await?;
    futures_util::pin_mut!(stream);
    while let Some(chunk) = stream.try_next().await? {
        file.write_all(&chunk).await.map_err(AppCommandError::io)?;
    }
    file.flush().await.map_err(AppCommandError::io)?;
    Ok(temporary)
}
