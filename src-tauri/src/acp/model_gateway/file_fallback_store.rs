//! 云端登记先核对归属，本地副本完整校验后原子落盘到当前会话目录。
use std::{
    io::Read,
    path::{Path, PathBuf},
};

use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use super::{
    error::GatewayError,
    file_upload::{FileTransfer, RegisteredFile},
    retry::CloudRequest,
    Runtime,
};

pub(super) async fn materialize(
    runtime: &Runtime,
    request: &CloudRequest<'_>,
    (directory, id): (&Path, &str),
) -> Result<Option<PathBuf>, GatewayError> {
    let api_url = super::target::resolve(&runtime.upstream, "/v1/files")?;
    let file = FileTransfer {
        client: &runtime.client,
        api_url: api_url.as_str(),
        token: request.token,
        scope: request.scope,
    }
    .resolve(id)
    .await?;
    if file.mime_type.starts_with("image/")
        || file.mime_type.starts_with("audio/")
        || file.mime_type.starts_with("video/")
    {
        return Ok(None);
    }
    let directory = directory.to_owned();
    let metadata = file.clone();
    let (path, cached) =
        super::work::blocking(runtime, move || local_target(&directory, &metadata)).await?;
    request.scope.check(request.token)?;
    if cached {
        return Ok(Some(path));
    }
    download(runtime, request, (&file, &path)).await?;
    Ok(Some(path))
}

fn local_target(directory: &Path, file: &RegisteredFile) -> Result<(PathBuf, bool), GatewayError> {
    let root = std::fs::canonicalize(directory)?;
    let account = file.file_id.split('.').next().unwrap_or_default();
    let base = root.join(".iyw-attachments");
    std::fs::create_dir_all(&base)?;
    let base = std::fs::canonicalize(base)?;
    if !base.starts_with(&root) {
        return Err(GatewayError::input(
            "Attachment directory is outside the session workspace",
        ));
    }
    let folder = base.join(account);
    std::fs::create_dir_all(&folder)?;
    let folder = std::fs::canonicalize(folder)?;
    if !folder.starts_with(&base) {
        return Err(GatewayError::input(
            "Attachment directory is outside the session workspace",
        ));
    }
    let extension = file.file_id.rsplit('.').next().unwrap_or("bin");
    let path = folder.join(format!("{}.{}", file.sha256, extension));
    let cached = verify_local(&path, file)?;
    Ok((path, cached))
}

fn verify_local(path: &Path, expected: &RegisteredFile) -> Result<bool, GatewayError> {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    if !metadata.file_type().is_file() || metadata.len() != expected.size_bytes {
        return Ok(false);
    }
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; super::limits::IO_BUFFER_BYTES];
    let mut size = 0;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        size += read as u64;
        if size > expected.size_bytes {
            return Ok(false);
        }
        hash.update(&buffer[..read]);
    }
    Ok(size == expected.size_bytes && format!("{:x}", hash.finalize()) == expected.sha256)
}

async fn download(
    runtime: &Runtime,
    request: &CloudRequest<'_>,
    (file, path): (&RegisteredFile, &Path),
) -> Result<(), GatewayError> {
    let url = reqwest::Url::parse(&file.file_url)
        .ok()
        .filter(|url| {
            url.scheme() == "https"
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
        })
        .ok_or_else(|| GatewayError::input("Invalid attachment download URL"))?;
    let response = runtime
        .client
        .get(url)
        .header("accept-encoding", "identity")
        .timeout(super::limits::PREPARE_TIMEOUT)
        .send()
        .await
        .map_err(GatewayError::cloud)?;
    if !response.status().is_success() {
        tracing::warn!(target: "model_gateway", status = response.status().as_u16(), "local attachment download failed");
        return Err(GatewayError::unavailable(
            "Original attachment could not be downloaded",
        ));
    }
    save_response(request, (file, path), response).await
}

async fn save_response(
    request: &CloudRequest<'_>,
    (file, path): (&RegisteredFile, &Path),
    response: reqwest::Response,
) -> Result<(), GatewayError> {
    let folder = path
        .parent()
        .ok_or_else(|| GatewayError::input("Invalid attachment directory"))?;
    let temporary = tempfile::NamedTempFile::new_in(folder)?;
    let mut output = tokio::fs::File::from_std(temporary.reopen()?);
    let mut hash = Sha256::new();
    let mut size = 0u64;
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(GatewayError::cloud)?;
        size = size.saturating_add(chunk.len() as u64);
        if size > file.size_bytes {
            return Err(GatewayError::input(
                "Attachment download exceeds registered size",
            ));
        }
        request.scope.check(request.token)?;
        hash.update(&chunk);
        output.write_all(&chunk).await?;
    }
    if size != file.size_bytes || format!("{:x}", hash.finalize()) != file.sha256 {
        return Err(GatewayError::unavailable(
            "Original attachment failed integrity verification",
        ));
    }
    output.flush().await?;
    drop(output);
    request.scope.check(request.token)?;
    temporary
        .persist(path)
        .map_err(|error| GatewayError::from(error.error))?;
    tracing::info!(target: "model_gateway", file_bytes = size, "original attachment restored for local tools");
    Ok(())
}
