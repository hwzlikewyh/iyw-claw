use super::{AppCommandError, EncodedChatImage, CHAT_IMAGE_INPUT_MAX_BYTES};
use crate::acp::model_gateway::{account_scope, file_upload::{self, FileDescriptor, FileTransfer}};
use crate::commands::{chat_image_upload, iyw_account, skill_market::client};
use futures_util::StreamExt;
use reqwest::Url;
use sea_orm::DatabaseConnection;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{io::{BufReader, Seek}, path::Path, sync::LazyLock};
use tokio::sync::Semaphore;

static TRANSFERS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(2));

pub(super) async fn prepare(
    db: &DatabaseConnection, path: &Path, name: &str,
) -> Result<Option<(EncodedChatImage, String)>, AppCommandError> {
    let meta = tokio::fs::metadata(path).await.map_err(AppCommandError::io)?;
    if meta.len() <= CHAT_IMAGE_INPUT_MAX_BYTES as u64 { return Ok(None); }
    if !path.is_absolute() || !meta.is_file() { return Err(AppCommandError::invalid_input("图片路径无效")); }
    let _permit = TRANSFERS.acquire().await.map_err(|_| AppCommandError::network("图片上传已结束"))?;
    let (path, filename) = (path.to_owned(), name.to_owned());
    let source = tokio::task::spawn_blocking(move || open_image(&path, filename)).await
        .map_err(|_| AppCommandError::io_error("图片读取任务失败"))??;
    let Some((descriptor, file)) = source else { return Ok(None) };
    let token = iyw_account::iyw_account_access_token_core(db).await?
        .ok_or_else(|| AppCommandError::authentication_failed("请先登录"))?;
    let scope = account_scope(token.expose()).map_err(|e| AppCommandError::authentication_failed(e.message))?;
    let http = client::http_client()?;
    let endpoint = client::endpoint("/v1/files")?;
    let registered = FileTransfer { client: &http, api_url: endpoint.as_str(), token: token.expose(), scope }
        .upload(&descriptor, file).await.map_err(|e| AppCommandError::network("大图直传失败").with_detail(e.message))?;
    chat_image_upload::check_managed_image(db, &registered.file_url).await?;
    let preview = preview_metadata(&http, token.expose(), &registered.file_id).await?;
    let bytes = download_preview(&http, &registered.file_url, &preview).await?;
    scope.check(token.expose()).map_err(|e| AppCommandError::authentication_failed(e.message))?;
    let (format, width, height) = super::inspect_image(&bytes)?;
    let mime_type = super::supported_mime(format)?;
    if mime_type != preview.mime_type { return Err(AppCommandError::invalid_input("预览格式与登记不一致")); }
    tracing::info!(target:"chat.image", source_bytes=descriptor.size_bytes, derived_bytes=bytes.len(), "prepared large TOS chat image");
    let delivery_url = if mime_type == registered.mime_type { registered.file_url } else { preview.image_url };
    Ok(Some((EncodedChatImage { bytes, mime_type, name: name.to_owned(), source_bytes: descriptor.size_bytes, width, height }, delivery_url)))
}

fn open_image(path: &Path, filename: String) -> Result<Option<(FileDescriptor, std::fs::File)>, AppCommandError> {
    let source = std::fs::File::open(path).map_err(AppCommandError::io)?;
    let mut reader = BufReader::new(source);
    let guessed = image::ImageReader::new(&mut reader).with_guessed_format().map_err(AppCommandError::io)?;
    let Some(mime) = guessed.format().and_then(|f| super::supported_mime(f).ok()) else { return Ok(None) };
    guessed.into_dimensions().map_err(super::formats::raster_error)?;
    reader.rewind().map_err(AppCommandError::io)?;
    let (file, sha256, size_bytes) = file_upload::snapshot_image(reader.into_inner())
        .map_err(|e| AppCommandError::io_error(e.message))?;
    Ok(Some((FileDescriptor { filename, mime_type: mime.into(), sha256, size_bytes }, file)))
}

#[derive(Deserialize)]
struct Preview { image_url: String, image_id: String, sha256: String, size_bytes: usize, mime_type: String }

async fn preview_metadata(client: &reqwest::Client, token: &str, id: &str) -> Result<Preview, AppCommandError> {
    let response = client.post(client::endpoint("/v1/images/input/prepare")?).header("token", token)
        .json(&serde_json::json!({"operation":"preview","image_id":id})).send().await
        .map_err(|_| AppCommandError::network("获取大图预览失败"))?;
    if !response.status().is_success() { return Err(AppCommandError::network("服务暂时无法生成这张图片的预览").with_detail(response.status().to_string())); }
    let result: Preview = response.json().await.map_err(|_| AppCommandError::network("图片预览元数据不完整"))?;
    if result.image_id.split('.').next() != id.split('.').next() ||
        result.image_id.split('.').nth(1) != Some(result.sha256.as_str()) ||
        result.size_bytes == 0 || result.size_bytes > CHAT_IMAGE_INPUT_MAX_BYTES {
        return Err(AppCommandError::invalid_input("图片预览校验失败"));
    }
    Ok(result)
}

async fn download_preview(client: &reqwest::Client, original: &str, preview: &Preview) -> Result<Vec<u8>, AppCommandError> {
    let invalid = || AppCommandError::invalid_input("图片预览地址无效");
    let url = Url::parse(&preview.image_url).map_err(|_| invalid())?;
    let source = Url::parse(original).map_err(|_| invalid())?;
    if url.origin() != source.origin() || url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return Err(invalid());
    }
    let response = client.get(url).send().await.map_err(|_| AppCommandError::network("读取 TOS 图片预览失败"))?;
    if !response.status().is_success() { return Err(AppCommandError::network("TOS 图片预览不可用")); }
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| AppCommandError::network("图片预览下载中断"))?;
        if bytes.len() + chunk.len() > preview.size_bytes { return Err(AppCommandError::invalid_input("图片预览长度不一致")); }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.len() != preview.size_bytes || format!("{:x}", Sha256::digest(&bytes)) != preview.sha256 {
        return Err(AppCommandError::invalid_input("图片预览摘要不一致"));
    }
    Ok(bytes)
}
