use reqwest::header::HeaderValue;
use rmcp::model::CallToolResult;
use rmcp::ErrorData;
use serde_json::{json, Value};

use super::iyw_service::IywGatewayService;
use super::tool_identity::FETCH_URL_TOOL;

mod http;
mod request;
mod response;

pub(super) fn tool() -> Value {
    json!({
        "name": FETCH_URL_TOOL,
        "description": "Call a known IYW website API using the current iyw-claw login. Provide description naming the current action; it is displayed as progress, never sent to the API. For commerce/videoGenerator, send a JSON POST with modelChannel=4 and videoModel=low by default. The host asks before every premium submission. Stop if not approved. The iyw-capability-gateway Skill indexes business APIs by domain; load only the matching reference. Remaining business operations use this tool, while image generation/processing and upload use dedicated tools. Supports HTTPS iyw.cn and all subdomain levels, except disabled operations. Built-in image-to-3d and its ImageTo3D endpoint are disabled; never retry them through this tool, browser UI or another wrapper. Use endpoints and parameters from the user, official documentation, or observed requests. Supports GET, POST (default), PUT, PATCH, DELETE, HEAD, and OPTIONS; method names are case-insensitive. GET/HEAD cannot carry bodies. body_type selects json (default), form (URL-encoded fields), or text (raw string, including XML); override content-type in headers when needed. query and form fields accept scalars or scalar arrays (repeated keys), with null omitted. The host supplies the current token and browser defaults (Origin https://tu.iyw.cn, Referer https://tu.iyw.cn/trendPop?from=portal). Additional headers may override defaults but cannot replace credentials, Host, or transport headers. For www.iyw.cn/gateway/, /msgapi/, and /api/ the host also supplies the iyuanwu_token Cookie and portal Origin/Referer. Never supply tokens or cookies. Every tool execution returns the outputSchema envelope: ok, status, content_type, body_type, body, error. ok means HTTP 2xx and a complete response, not business success; inspect body business codes/messages. body_type is json, text, base64, or empty. Failures preserve HTTP status/body when available; status is null before any response. HTTP non-2xx and tool failures set the MCP error flag. The HTTP timeout defaults to 60 seconds and timeout_seconds accepts 1-900; encoded request and raw response bodies are limited to 2 MiB. Follow at most five redirects within the allowed HTTPS domains; rejected redirects return 3xx. No automatic retries: a timeout/cancellation or incomplete response may follow an executed operation. Only perform user-authorized operations and never blindly resubmit writes. Prefer dedicated tools when available, such as generate_iyw_image for image production and upload_iyw_file for arbitrary local files up to 1 GiB. No capability search/read is required.",
        "inputSchema": {
            "type": "object",
            "required": ["url", "description"],
            "properties": {
                "description": super::iyw_progress::schema(),
                "timeout_seconds": {"type": "integer", "minimum": 1, "maximum": request::MAX_TIMEOUT_SECONDS, "default": request::DEFAULT_TIMEOUT_SECONDS, "description": "Per-request HTTP timeout, in seconds. Default 60; use the documented budget for slow operations, e.g. 90 for product copy/planning or 600 for knowledge creation/deletion and batch archive downloads. Streaming responses are still buffered and the 2 MiB body limits remain. No automatic retry."},
                "url": {"type": "string", "minLength": 1, "description": "Absolute HTTPS URL on iyw.cn or any subdomain. No URL credentials or fragments."},
                "method": {"type": "string", "default": "POST", "description": "GET, POST, PUT, PATCH, DELETE, HEAD, or OPTIONS (case-insensitive)."},
                "query": request::fields_schema(),
                "headers": {"type": "object", "additionalProperties": {"type": "string"}, "description": "Optional HTTP headers. Authentication (including tokenInfo), cookies, Host, framing, connection, and proxy headers are reserved for the host."},
                "body_type": {"type": "string", "enum": ["json", "form", "text"], "default": "json"},
                "body": {"description": "Body encoded according to body_type. json accepts any JSON value (including null); form requires an object with scalar/array fields; text requires a string. Omit for GET/HEAD. Encoded limit: 2 MiB."}
            },
            "additionalProperties": false
        },
        "outputSchema": response::schema(),
        "annotations": {
            "readOnlyHint": false,
            "destructiveHint": true,
            "idempotentHint": false,
            "openWorldHint": true
        }
    })
}

pub(super) async fn fetch(
    service: &IywGatewayService,
    arguments: Value,
    approval: super::iyw_video_policy::VideoApproval,
) -> Result<CallToolResult, ErrorData> {
    let client = http::client()?;
    let (mut request, charge) = request::prepare(&client, arguments)?;
    if let Some(charge) = charge {
        Box::pin(approval.confirm(charge)).await?;
    }
    let credential = if request.url().host_str() == Some("scm-demo.iyw.cn") {
        service.product_context().await.map(|(token, org)| (token, Some(org)))
    } else { service.token().await.map(|token| (token, None)) };
    let (token, org) = credential.map_err(|error| {
        ErrorData::invalid_request(
            error.message,
            Some(json!({
                "code": "authentication_error", "execution_status": "not_started"
            })),
        )
    })?;
    let mut token_header = HeaderValue::from_str(&token)
        .map_err(|_| invalid("IYW login token is not a valid HTTP header"))?;
    token_header.set_sensitive(true);
    request.headers_mut().insert("token", token_header);
    if let Some(org) = org {
        let header = HeaderValue::from_str(&org).map_err(|_| invalid("Workspace code is not a valid header"))?;
        request.headers_mut().insert("iywCode", header);
    }
    add_portal_cookie(&mut request, &token)?;
    tracing::info!(target: "builtin_mcp", host = request.url().host_str(),
        method = request.method().as_str(), "[iyw-fetch] request started");
    response::execute(&client, request, &token).await
}

fn add_portal_cookie(request: &mut reqwest::Request, token: &str) -> Result<(), ErrorData> {
    let url = request.url();
    let portal = url.host_str() == Some("www.iyw.cn")
        && ["/gateway/", "/msgapi/", "/api/"]
            .iter()
            .any(|prefix| url.path().starts_with(prefix));
    if !portal {
        return Ok(());
    }
    if !token
        .bytes()
        .all(|byte| matches!(byte, 0x21 | 0x23..=0x2b | 0x2d..=0x3a | 0x3c..=0x5b | 0x5d..=0x7e))
    {
        return Err(invalid("IYW login token is not a valid cookie value"));
    }
    let mut cookie = HeaderValue::from_str(&format!("iyuanwu_token={token}"))
        .map_err(|_| invalid("IYW login token is not a valid cookie value"))?;
    cookie.set_sensitive(true);
    request
        .headers_mut()
        .insert(reqwest::header::COOKIE, cookie);
    request
        .headers_mut()
        .entry(reqwest::header::ORIGIN)
        .or_insert(HeaderValue::from_static("https://www.iyw.cn"));
    request
        .headers_mut()
        .entry(reqwest::header::REFERER)
        .or_insert(HeaderValue::from_static("https://www.iyw.cn/"));
    Ok(())
}

fn invalid(message: &'static str) -> ErrorData {
    tracing::warn!(target: "builtin_mcp", reason = message,
        execution_status = "not_started", "[iyw-fetch] request rejected");
    ErrorData::invalid_params(
        message,
        Some(json!({
            "code": "invalid_request", "execution_status": "not_started"
        })),
    )
}

pub(super) fn failure(error: ErrorData) -> CallToolResult {
    response::failure(error)
}

pub(super) fn cancelled() -> ErrorData {
    ErrorData::invalid_request(
        "IYW request cancelled or authority revoked; execution may have occurred. Do not retry writes blindly.",
        Some(json!({"code": "cancelled", "execution_status": "unknown"})),
    )
}
