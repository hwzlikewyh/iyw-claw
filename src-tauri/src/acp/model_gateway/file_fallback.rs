use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use super::{
    error::GatewayError, error_response::FileInputError, file_fallback_body, retry::CloudRequest,
    spool::UploadBody, Runtime,
};

pub(super) async fn send(
    runtime: &Arc<Runtime>,
    mut request: CloudRequest<'_>,
    (body, path): (UploadBody, &str),
) -> Result<reqwest::Response, GatewayError> {
    let response = request.send(body.clone(), path).await?;
    if path == "/v1/responses" && request.method == axum::http::Method::POST {
        if let Some(location) = response
            .extensions()
            .get::<super::image_fallback::RejectedImage>()
            .copied()
        {
            return super::image_fallback::recover(runtime, request, (response, body, location))
                .await;
        }
    }
    let Some(error) = response.extensions().get::<FileInputError>() else {
        return Ok(response);
    };
    let Some(turn) = request.retry_turn.as_ref() else {
        return Ok(response);
    };
    let Some(directory) = turn.working_dir().await else {
        return Ok(response);
    };
    if !matches!(
        path,
        "/v1/responses" | "/v1/chat/completions" | "/anthropic/v1/messages" | "/v1/messages"
    ) {
        return Ok(response);
    }
    let reason = error.0;
    let Some(prepared) = recover(runtime, &request, (body, directory, reason)).await? else {
        return Ok(response);
    };
    request.scope.check(request.token)?;
    if !turn.active().await {
        return Ok(response);
    }
    request.content_length = prepared.len();
    tracing::info!(target: "model_gateway", reason, "retrying document request with local filesystem attachments");
    drop(response);
    // 仅回退一次；新请求的失败沿既有错误路径返回，不再次重放附件。
    request.send(prepared.into_upload(), path).await
}

async fn recover(
    runtime: &Arc<Runtime>,
    request: &CloudRequest<'_>,
    (body, directory, reason): (UploadBody, PathBuf, &str),
) -> Result<Option<super::spool::Spool>, GatewayError> {
    let deadline = tokio::time::Instant::now() + super::limits::PREPARE_TIMEOUT;
    let prepared =
        tokio::time::timeout_at(deadline, prepare(runtime, request, (body, directory))).await;
    match prepared {
        Ok(Ok(prepared)) => Ok(prepared),
        Ok(Err(error)) if matches!(error.status.as_u16(), 401 | 403 | 409) => Err(error),
        outcome => {
            let code = match outcome {
                Ok(Err(error)) => error.code,
                _ => "local_file_recovery_timeout",
            };
            tracing::warn!(target: "model_gateway", reason, code, "local document fallback failed");
            Err(GatewayError {
                status: axum::http::StatusCode::UNPROCESSABLE_ENTITY,
                code: "file_local_fallback_failed",
                message: "The model could not read the attachment and local file recovery failed. Reattach the original file and try again.",
            })
        }
    }
}

async fn prepare(
    runtime: &Arc<Runtime>,
    request: &CloudRequest<'_>,
    (body, directory): (UploadBody, PathBuf),
) -> Result<Option<super::spool::Spool>, GatewayError> {
    let _permit = runtime
        .images
        .acquire()
        .await
        .map_err(|_| GatewayError::unavailable("Attachment recovery queue closed"))?;
    let snapshot = body.snapshot().await?;
    let (value, ids) =
        super::work::blocking(runtime, move || file_fallback_body::collect(snapshot)).await?;
    if ids.is_empty() {
        return Ok(None);
    }
    let mut files = BTreeMap::new();
    for id in ids {
        request.scope.check(request.token)?;
        let Some(path) =
            super::file_fallback_store::materialize(runtime, request, (&directory, &id)).await?
        else {
            continue;
        };
        files.insert(id, format!(
            "Local file path (use filesystem tools, not MCP resources): {}\nThe model's native document input is unavailable. Read this original attachment with local file tools before answering. For PDF or Office documents, use the installed document tools to extract text and inspect pages as needed.",
            path.display()
        ));
    }
    if files.is_empty() {
        return Ok(None);
    }
    tracing::info!(target: "model_gateway", file_count = files.len(), "local document attachments prepared");
    super::work::blocking(runtime, move || file_fallback_body::rewrite(value, files))
        .await
        .map(Some)
}
