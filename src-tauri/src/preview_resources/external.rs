//! 外部地址预览代理。
//!
//! 知识库对象存储只对网页端来源开放 CORS，桌面 `tauri.localhost` 与自部署
//! 服务端来源的跨域读取会被拒绝；pdf.js、模型和设计稿预览依赖 `fetch` 读取
//! 字节，因此由后端按预览租约转发。仅允许默认端口、无凭据的 HTTPS
//! `*.iyw.cn` / `*.volces.com` 存储地址，且不跟随重定向，避免成为 SSRF 跳板。

use std::sync::LazyLock;
use std::time::Duration;

use axum::{
    body::Body,
    extract::Request,
    http::{header, StatusCode},
    response::Response,
};
use futures_util::StreamExt;
use reqwest::Url;
use tokio_util::sync::CancellationToken;

use crate::app_error::AppCommandError;

const ALLOWED_HOST_SUFFIXES: [&str; 2] = [".iyw.cn", ".volces.com"];
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);

static HTTP_CLIENT: LazyLock<Result<reqwest::Client, String>> = LazyLock::new(|| {
    reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| error.to_string())
});

fn client() -> Result<reqwest::Client, AppCommandError> {
    HTTP_CLIENT.as_ref().cloned().map_err(|error| {
        AppCommandError::configuration_invalid("Failed to initialize preview client")
            .with_detail(error.clone())
    })
}

fn network_error(error: reqwest::Error) -> AppCommandError {
    AppCommandError::network(format!(
        "Preview source request failed: {}",
        error.without_url()
    ))
}

/// 校验预览地址：仅接受默认端口、无凭据的 HTTPS 存储域名。
pub(super) fn parse_allowed_url(raw: &str) -> Result<Url, AppCommandError> {
    let mut url = Url::parse(raw.trim())
        .map_err(|_| AppCommandError::invalid_input("Invalid preview URL"))?;
    let allowed_host = url.host_str().is_some_and(|host| {
        ALLOWED_HOST_SUFFIXES
            .iter()
            .any(|suffix| host.ends_with(suffix))
    });
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !allowed_host
    {
        return Err(AppCommandError::invalid_input(
            "Preview URL is not an allowed storage address",
        ));
    }
    url.set_fragment(None);
    Ok(url)
}

/// 打开预览前探测源地址可读性与总大小：只取首字节，超过类型上限时拒绝。
pub(super) async fn probe(url: &Url, limit: u64) -> Result<u64, AppCommandError> {
    let response = client()?
        .get(url.clone())
        .header(header::RANGE, "bytes=0-0")
        .timeout(PROBE_TIMEOUT)
        .send()
        .await
        .map_err(network_error)?;
    let status = response.status();
    if !status.is_success() {
        return Err(AppCommandError::network(format!(
            "Preview source unavailable (HTTP {})",
            status.as_u16()
        )));
    }
    // 206 从 `Content-Range: bytes 0-0/<总大小>` 取值；源不支持 Range 时按 200 的长度。
    let size = if status == StatusCode::PARTIAL_CONTENT {
        response
            .headers()
            .get(header::CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.rsplit_once('/'))
            .and_then(|(_, total)| total.parse::<u64>().ok())
    } else {
        response.content_length()
    }
    .unwrap_or(0);
    if size > limit {
        return Err(AppCommandError::invalid_input(
            "File exceeds preview size limit",
        ));
    }
    Ok(size)
}

/// 转发单次字节读取：只透传 Range 条件头和必要响应头，并统一加沙箱 CSP，
/// 防止存储中的 HTML/SVG 被直接打开时在应用源下执行脚本。
pub(super) async fn proxy(
    url: &Url,
    name: &str,
    request: Request,
    cancel: CancellationToken,
) -> Result<Response, AppCommandError> {
    // 外部来源只代理主文件，不解析模型同目录的相对资源。
    if name != "file" {
        return Err(AppCommandError::not_found("Preview asset not found"));
    }
    let mut outgoing = client()?.get(url.clone());
    for key in ["range", "if-range"] {
        if let Some(value) = request.headers().get(key) {
            outgoing = outgoing.header(key, value);
        }
    }
    let incoming = tokio::select! {
        _ = cancel.cancelled() => return Err(AppCommandError::not_found("Preview closed")),
        response = outgoing.send() => response.map_err(network_error)?,
    };
    let mut response = Response::builder().status(incoming.status());
    for key in [
        "content-type",
        "content-length",
        "content-range",
        "accept-ranges",
        "etag",
        "last-modified",
    ] {
        if let Some(value) = incoming.headers().get(key) {
            response = response.header(key, value);
        }
    }
    let body = incoming.bytes_stream().take_until(cancel.cancelled_owned());
    response
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::CONTENT_DISPOSITION, "inline")
        .header(header::REFERRER_POLICY, "no-referrer")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(
            header::CONTENT_SECURITY_POLICY,
            "sandbox; default-src 'none'",
        )
        .body(Body::from_stream(body))
        .map_err(|_| AppCommandError::invalid_input("Invalid preview response"))
}
