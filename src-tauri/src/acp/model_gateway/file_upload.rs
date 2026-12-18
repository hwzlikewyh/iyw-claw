use std::{collections::HashMap, time::Duration};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_util::io::ReaderStream;

use super::error::GatewayError;

const TRANSFER_TIMEOUT: Duration = Duration::from_secs(600);
const FILE_METADATA_BYTES: usize = 64 * 1024;
const MAX_FILE_BYTES: u64 = 100 * 1024 * 1024;

#[derive(Clone, Serialize)]
pub(crate) struct FileDescriptor {
    pub filename: String,
    pub mime_type: String,
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct RegisteredFile {
    pub file_id: String,
    pub file_url: String,
    pub mime_type: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub found: bool,
}

#[derive(Deserialize)]
struct UploadResponse {
    found: bool,
    upload: Option<Ticket>,
}

#[derive(Deserialize)]
struct Ticket {
    url: String,
    headers: HashMap<String, String>,
}

pub(crate) struct FileTransfer<'a> {
    pub client: &'a Client,
    pub api_url: &'a str,
    pub token: &'a str,
    pub scope: super::auth::AccountScope,
}

impl FileDescriptor {
    pub(crate) fn from_file(
        path: &std::path::Path,
        mime: &str,
    ) -> Result<(Self, std::fs::File), GatewayError> {
        let source = std::fs::File::open(path)?;
        if !source.metadata()?.is_file() {
            return Err(GatewayError::input("Attachment is not a regular file"));
        }
        let (output, digest, size) = snapshot(source)?;
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("attachment")
            .to_owned();
        Ok((
            Self {
                filename,
                mime_type: mime.to_owned(),
                size_bytes: size,
                sha256: digest,
            },
            output,
        ))
    }
}

pub(super) fn snapshot(
    source: impl std::io::Read,
) -> Result<(std::fs::File, String, u64), GatewayError> {
    snapshot_with_limit(source, Some(MAX_FILE_BYTES))
}

pub(crate) fn snapshot_image(source: std::fs::File) -> Result<(std::fs::File, String, u64), GatewayError> {
    snapshot_with_limit(source, None)
}

fn snapshot_with_limit(
    mut source: impl std::io::Read,
    limit: Option<u64>,
) -> Result<(std::fs::File, String, u64), GatewayError> {
    use sha2::{Digest, Sha256};
    use std::io::{Seek, Write};
    let mut file = tempfile::tempfile()?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; super::limits::IO_BUFFER_BYTES];
    let mut size = 0;
    loop {
        let n = source.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        if limit.is_some_and(|max| size > max) {
            return Err(GatewayError::input("File exceeds 100 MiB"));
        }
        hash.update(&buffer[..n]);
        file.write_all(&buffer[..n])?;
    }
    if size == 0 {
        return Err(GatewayError::input("File is empty"));
    }
    file.rewind()?;
    Ok((file, format!("{:x}", hash.finalize()), size))
}

impl FileTransfer<'_> {
    pub(super) async fn resolve(&self, id: &str) -> Result<RegisteredFile, GatewayError> {
        let value = self
            .metadata(&json!({"operation": "resolve", "file_id": id}))
            .await?;
        let file: RegisteredFile = serde_json::from_value(value)
            .map_err(|_| GatewayError::unavailable("Invalid file resolution response"))?;
        let digest = id.split('.').nth(1).unwrap_or_default();
        let expected = FileDescriptor {
            filename: id.to_owned(),
            mime_type: file.mime_type.clone(),
            sha256: digest.to_owned(),
            size_bytes: file.size_bytes,
        };
        validate_registration(&file, &expected)?;
        if file.file_id != id || file.size_bytes == 0 || file.size_bytes > MAX_FILE_BYTES {
            return Err(GatewayError::input("Invalid resolved attachment"));
        }
        Ok(file)
    }

    pub(crate) async fn upload(
        &self,
        descriptor: &FileDescriptor,
        file: std::fs::File,
    ) -> Result<RegisteredFile, GatewayError> {
        self.scope.check(self.token)?;
        let mut payload = serde_json::to_value(descriptor)
            .map_err(|_| GatewayError::input("Invalid file metadata"))?;
        payload["operation"] = json!("init");
        let initial = self.metadata(&payload).await?;
        let ticket: UploadResponse = serde_json::from_value(initial.clone())
            .map_err(|_| GatewayError::unavailable("Invalid file upload ticket"))?;
        let completed = if ticket.found {
            initial
        } else {
            let ticket = ticket
                .upload
                .ok_or_else(|| GatewayError::unavailable("Missing direct upload ticket"))?;
            let uploaded = self.put(ticket, file, descriptor.size_bytes).await;
            self.scope.check(self.token)?;
            payload["operation"] = json!("complete");
            match self.metadata(&payload).await {
                Ok(value) => value,
                Err(error) if error.status.is_client_error() => return Err(error),
                Err(error) => return Err(uploaded.err().unwrap_or(error)),
            }
        };
        let result: RegisteredFile = serde_json::from_value(completed)
            .map_err(|_| GatewayError::unavailable("Invalid file registration response"))?;
        validate_registration(&result, descriptor)?;
        self.scope.check(self.token)?;
        tracing::info!(target: "model_gateway", file_bytes = result.size_bytes,
            reused = ticket.found, "TOS file verified and registered");
        Ok(result)
    }

    async fn metadata(&self, payload: &Value) -> Result<Value, GatewayError> {
        use futures_util::StreamExt;
        self.scope.check(self.token)?;
        let request = self
            .client
            .post(self.api_url)
            .header("token", self.token)
            .json(payload);
        let response =
            crate::network::send_metadata_request(request, super::limits::PREPARE_TIMEOUT, || {
                self.scope.check(self.token).is_ok()
            })
            .await
            .map_err(GatewayError::cloud)?;
        self.scope.check(self.token)?;
        if !response.status().is_success() {
            return Err(GatewayError {
                status: response.status(),
                code: "file_registration_failed",
                message: "Fusion file registration failed",
            });
        }
        let mut stream = response.bytes_stream();
        let mut data = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(GatewayError::cloud)?;
            if data.len() + chunk.len() > FILE_METADATA_BYTES {
                return Err(GatewayError::unavailable("File metadata exceeds limit"));
            }
            data.extend_from_slice(&chunk);
        }
        self.scope.check(self.token)?;
        serde_json::from_slice(&data)
            .map_err(|_| GatewayError::unavailable("Invalid file metadata response"))
    }

    async fn put(
        &self,
        ticket: Ticket,
        file: std::fs::File,
        size: u64,
    ) -> Result<(), GatewayError> {
        let url = reqwest::Url::parse(&ticket.url)
            .ok()
            .filter(|url| {
                url.scheme() == "https"
                    && url.host_str().is_some()
                    && url.username().is_empty()
                    && url.password().is_none()
            })
            .ok_or_else(|| GatewayError::input("Invalid TOS upload URL"))?;
        let mut request = self
            .client
            .put(url)
            .timeout(TRANSFER_TIMEOUT)
            .header("content-length", size);
        for (name, value) in ticket.headers {
            let name = name.to_ascii_lowercase();
            if name == "content-type" || name.starts_with("x-tos-") {
                request = request.header(name, value);
            }
        }
        let response = request
            .body(reqwest::Body::wrap_stream(ReaderStream::new(
                tokio::fs::File::from_std(file),
            )))
            .send()
            .await
            .map_err(|_| GatewayError::unavailable("TOS file upload was interrupted"))?;
        if !response.status().is_success() && response.status().as_u16() != 409 {
            return Err(GatewayError::unavailable("TOS rejected the file upload"));
        }
        Ok(())
    }
}

fn validate_registration(
    file: &RegisteredFile,
    expected: &FileDescriptor,
) -> Result<(), GatewayError> {
    let id = file
        .file_id
        .strip_prefix("iyw-file-v1-")
        .or_else(|| file.file_id.strip_prefix("iyw-image-v1-"));
    let parts: Vec<_> = id.unwrap_or_default().split('.').collect();
    if !file.found
        || parts.len() != 3
        || parts[0].len() != 64
        || !parts[0]
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        || parts[1] != expected.sha256
        || file.sha256 != expected.sha256
        || file.mime_type != expected.mime_type
        || file.size_bytes != expected.size_bytes
        || !file.file_url.starts_with("https://")
    {
        return Err(GatewayError::unavailable(
            "Registered file does not match the uploaded object",
        ));
    }
    Ok(())
}
