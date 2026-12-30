//! Shared retry and transport fallback decisions for Responses requests.
//! Required compaction shares sampling's retry policy. Optional post-turn work stays bounded.
//! Content-filter guidance is recorded for sampling requests before retry decisions.
//! Server advice controls timing without extending configured retry limits.

use std::time::Duration;

use crate::client::ModelClientSession;
use crate::context::ContentFilterGuidance;
use crate::context::ContextualUserFragment;
use crate::session::session::Session;
use crate::session::step_context::StepContext;
use crate::session::turn_context::TurnContext;
use chrono::DurationRound;
use chrono::TimeDelta;
use chrono::Utc;
use codex_analytics::CompactionPhase;
use codex_client::RetryOperation;
use codex_features::Feature;
use codex_http_client::RetryAfter;
use codex_protocol::error::CodexErr;
use codex_protocol::error::CodexErrKind;
use codex_protocol::error::CodexErrorDetails;
use codex_protocol::protocol::ErrorEvent;
use codex_protocol::protocol::EventMsg;
use codex_protocol::protocol::StreamErrorEvent;
use codex_protocol::protocol::WarningEvent;
use http::StatusCode;
use tokio::time::Instant;
use tracing::warn;

mod empty_stream;
pub(crate) use empty_stream::EmptyStream;

const LONG_RETRY_WAIT: Duration = Duration::from_secs(10);
const MAX_REMOTE_COMPACTION_V2_STREAM_RETRIES: u64 = 2;
const INITIAL_CONNECTION_RETRY_DELAY: Duration = Duration::from_secs(10);
const MAX_CONNECTION_RETRY_DELAY: Duration = Duration::from_secs(120);
const MANAGED_GATEWAY_PROVIDER: &str = "iyw-claw";
pub(crate) const MANAGED_GATEWAY_MAX_RETRIES: u64 = 3;
const SILENT_TIMEOUT_RETRIES: u64 = 5;
const VISIBLE_TIMEOUT_RETRIES: u64 = 10;
const EMPTY_STREAM_RETRIES: u64 = 1;

pub(crate) fn is_request_too_large(err: &CodexErr) -> bool {
    matches!(err.details(), CodexErrorDetails::UnexpectedStatus(response)
        if response.status == http::StatusCode::PAYLOAD_TOO_LARGE)
}

pub(crate) fn is_retryable_response_error(provider_name: &str, err: &CodexErr) -> bool {
    if is_managed_gateway_timeout(provider_name, err)
        || (provider_name == MANAGED_GATEWAY_PROVIDER && gateway_stream_timeout(err))
    {
        return false;
    }
    if rejected_encrypted_context(err) || is_output_limit_stream_error(err) {
        return false;
    }
    if let CodexErrorDetails::UnexpectedStatus(response) = err.details() {
        if response.status.is_client_error() {
            return matches!(
                response.status,
                http::StatusCode::REQUEST_TIMEOUT
                    | http::StatusCode::CONFLICT
                    | http::StatusCode::TOO_MANY_REQUESTS
            );
        }
    }
    err.retry_delay(1).is_some()
}

pub(crate) fn can_skip_early_compaction(turn: &TurnContext, error: &CodexErr) -> bool {
    // 仅放过提前摘要的传输故障。限流、拒绝、计费和取消继续由原回合处理。
    if error.retry_after().is_some() {
        return false;
    }
    let provider = turn.provider.info().name.as_str();
    match error.details() {
        CodexErrorDetails::Stream(_) => {
            gateway_stream_timeout(error) || is_retryable_response_error(provider, error)
        }
        CodexErrorDetails::UnexpectedStatus(response) => {
            response.status.is_server_error() && error.retry_delay(1).is_some()
        }
        CodexErrorDetails::ResponseStreamFailed(_) | CodexErrorDetails::ConnectionFailed(_) => {
            error.http_status_code_value().is_none_or(|code| {
                StatusCode::from_u16(code).is_ok_and(|status| status.is_server_error())
            })
        }
        CodexErrorDetails::InternalServerError
        | CodexErrorDetails::RequestTimeout
        | CodexErrorDetails::Timeout => true,
        _ => false,
    }
}

fn gateway_stream_timeout(error: &CodexErr) -> bool {
    matches!(
        error.details(),
        CodexErrorDetails::Stream(detail)
            if matches!(detail.trim(), "upstream_timeout" | "upstream stream timed out waiting for content")
    )
}

// SSE 解析器可能只保留上游 message。仅识别明确的校验拒绝，普通断流仍可重连。
fn rejected_encrypted_context(err: &CodexErr) -> bool {
    let CodexErrorDetails::Stream(detail) = err.details() else {
        return false;
    };
    let message = detail.trim();
    message == "invalid_encrypted_content"
        || message.starts_with("invalid_encrypted_content:")
        || (message.starts_with("The encrypted content ")
            && message.contains(" could not be verified"))
}

fn is_output_limit_stream_error(err: &CodexErr) -> bool {
    match err.details() {
        CodexErrorDetails::ResponseIncomplete(error) => error.reason == "max_output_tokens",
        CodexErrorDetails::Stream(detail) => {
            detail
                .strip_prefix("Incomplete response returned, reason:")
                .and_then(|reason| reason.split_whitespace().next())
                == Some("max_output_tokens")
        }
        _ => false,
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum ResponsesStreamRequest {
    Sampling,
    LocalCompaction(CompactionPhase),
    RemoteCompactionV2(CompactionPhase),
}

pub(crate) fn terminal_error_event(err: &CodexErr, message_prefix: Option<String>) -> ErrorEvent {
    let mut error_event = err.to_error_event(message_prefix);
    if let CodexErrorDetails::RetryLimit(limit) = err.details()
        && limit.status == StatusCode::TOO_MANY_REQUESTS
    {
        // This message is replayed on resume, so keep the deadline independent of display time.
        if let Some(delay) = err.server_retry_delay().filter(|delay| !delay.is_zero())
            && let Ok(delay) = TimeDelta::from_std(delay)
            && let Some(deadline) = Utc::now().checked_add_signed(delay)
            && let Ok(deadline) = deadline.duration_round_up(TimeDelta::seconds(1))
        {
            let retry_at = deadline.format("%Y-%m-%d %H:%M:%S UTC");
            error_event
                .message
                .push_str(&format!(". Try again at {retry_at}."));
        } else {
            error_event.message.push_str(
                ". Try again later. If this keeps happening, check your provider's rate limits.",
            );
        }
    }
    error_event
}

/// A new generation cannot repair a terminal provider response or settle the
/// previous attempt's bill. Preserve these outcomes across transport retries,
/// same-turn steering, and compaction's fallback to another model.
pub(crate) fn is_terminal_sampling_outcome(error: &CodexErr) -> bool {
    matches!(
        error.details(),
        CodexErrorDetails::ResponseIncomplete(_)
            | CodexErrorDetails::UsageAccountingFailed(_)
            | CodexErrorDetails::SessionBudgetExceeded
            | CodexErrorDetails::APISpendLimitExceeded(_)
            | CodexErrorDetails::GatewaySpendLimitExceeded { .. }
            | CodexErrorDetails::InferenceHookDenied { .. }
    )
}

#[derive(Default)]
pub(crate) struct ResponsesStreamRetryState {
    retries: u64,
    connection_retries: u64,
    pc_timeout_retries: u64,
    pub(crate) empty_stream: EmptyStream,
}

fn connection_backoff(attempt: u64) -> Duration {
    codex_client::backoff(
        INITIAL_CONNECTION_RETRY_DELAY,
        attempt.clamp(1, u64::from(u32::MAX)),
    )
    .min(MAX_CONNECTION_RETRY_DELAY)
}

pub(crate) fn model_retry_delay(err: &CodexErr, attempt: u64) -> Option<Duration> {
    let delay = err.retry_delay(attempt)?;
    if err.retry_after().is_some() {
        return Some(delay);
    }
    match err.details() {
        CodexErrorDetails::ConnectionFailed(_)
        | CodexErrorDetails::ResponseStreamFailed(_)
        | CodexErrorDetails::Stream(_)
        | CodexErrorDetails::UnexpectedStatus(_)
        | CodexErrorDetails::RateLimitExceeded(_)
        | CodexErrorDetails::InternalServerError
        | CodexErrorDetails::Io(_)
        | CodexErrorDetails::RequestTimeout
        | CodexErrorDetails::Timeout => Some(connection_backoff(attempt)),
        _ => Some(delay),
    }
}

/// Server retry advice retained after stream retries are exhausted. The turn ID
/// prevents a reused Guardian session from applying advice from an earlier review.
pub(crate) struct ExhaustedResponseRetry {
    pub(crate) turn_id: String,
    pub(crate) retry_at: Option<tokio::time::Instant>,
}

/// Returns `Ok(())` when the caller should retry the request loop, or the original error when
/// it is terminal or the retry budget is exhausted.
#[tracing::instrument(level = "trace", skip_all, fields(request = ?request))]
pub(crate) async fn handle_response_stream_error(
    retry_state: &mut ResponsesStreamRetryState,
    err: CodexErr,
    client_session: &mut ModelClientSession,
    sess: &Session,
    step_context: &StepContext,
    request: ResponsesStreamRequest,
) -> Result<(), CodexErr> {
    let turn_context = &step_context.turn;
    let provider_name = turn_context.provider.info().name.as_str();
    if rejected_encrypted_context(&err) {
        warn!(turn_id = %turn_context.sub_id, "upstream rejected encrypted context; skipping retry");
        return Err(CodexErr::InvalidRequest(
            "模型服务无法校验本次会话的加密上下文。请保留原会话，新建会话并附上必要的原始材料继续（invalid_encrypted_content）。".into(),
        ));
    }
    // 提前压缩仍在原预算内，可恢复的传输失败直接交给回合继续，避免额外等待重试。
    if !matches!(request, ResponsesStreamRequest::Sampling)
        && turn_context.is_early_compaction()
        && can_skip_early_compaction(turn_context, &err)
    {
        return Err(err);
    }
    let managed_gateway = provider_name == MANAGED_GATEWAY_PROVIDER;
    if managed_gateway
        && matches!(request, ResponsesStreamRequest::Sampling)
        && gateway_finished_retries(&err)
    {
        return Err(err);
    }
    let managed_gateway_timeout = is_managed_gateway_timeout(provider_name, &err);
    let empty_timeout = managed_gateway
        && matches!(request, ResponsesStreamRequest::Sampling)
        && gateway_stream_timeout(&err);
    let pc_timeout = matches!(request, ResponsesStreamRequest::Sampling)
        && managed_gateway_timeout
        && matches!(err.details(), CodexErrorDetails::UnexpectedStatus(response) if response.url.is_some());
    let max_retries = turn_context.provider.info().stream_max_retries();
    let max_retries = match request {
        ResponsesStreamRequest::Sampling if empty_timeout => max_retries.min(EMPTY_STREAM_RETRIES),
        ResponsesStreamRequest::Sampling if pc_timeout => {
            max_retries.min(SILENT_TIMEOUT_RETRIES + VISIBLE_TIMEOUT_RETRIES)
        }
        ResponsesStreamRequest::Sampling => max_retries.min(MANAGED_GATEWAY_MAX_RETRIES),
        ResponsesStreamRequest::LocalCompaction(_) if managed_gateway => {
            max_retries.min(MANAGED_GATEWAY_MAX_RETRIES)
        }
        ResponsesStreamRequest::LocalCompaction(_) => max_retries,
        ResponsesStreamRequest::RemoteCompactionV2(_) => {
            max_retries.min(MAX_REMOTE_COMPACTION_V2_STREAM_RETRIES)
        }
    };
    let retries_for_limit = if pc_timeout {
        retry_state.pc_timeout_retries
    } else {
        retry_state.retries
    };
    if managed_gateway_timeout {
        warn!(
            turn_id = %turn_context.sub_id,
            provider = %provider_name,
            retry_count = retries_for_limit,
            max_retries,
            action = if retries_for_limit < max_retries { "retry" } else { "stop" },
            "managed gateway returned 504; applying bounded request retry"
        );
    }
    // 请求体不变时重连无法消除 413，交由回合层进行有界压缩恢复。
    if is_request_too_large(&err) {
        warn!(
            turn_id = %turn_context.sub_id,
            ?request,
            "request body rejected with HTTP 413; skipping unchanged retry"
        );
        return Err(err);
    }
    if matches!(request, ResponsesStreamRequest::Sampling)
        && matches!(err.details(), CodexErrorDetails::ContentFilter)
    {
        let model_info = &step_context.settings.model_info;
        let guidance = ContentFilterGuidance {
            text: codex_prompts::ResolvedModelMessages::from_model(model_info)
                .content_filter_guidance()
                .to_string(),
        };
        sess.record_conversation_items(
            turn_context,
            model_info,
            &[ContextualUserFragment::into(guidance)],
        )
        .await;
    }
    // 余额、认证及参数错误不会因重连或切换传输而恢复。
    if !managed_gateway_timeout
        && !empty_timeout
        && !is_retryable_response_error(provider_name, &err)
    {
        return Err(err);
    }
    let (operation, phase) = match request {
        ResponsesStreamRequest::Sampling => (RetryOperation::Sampling, None),
        ResponsesStreamRequest::LocalCompaction(phase) => {
            (RetryOperation::LocalCompaction, Some(phase))
        }
        ResponsesStreamRequest::RemoteCompactionV2(phase) => {
            (RetryOperation::RemoteCompactionV2, Some(phase))
        }
    };
    let retry_count = retry_state.retries.saturating_add(1);
    let retry_number = retries_for_limit.saturating_add(1);
    let delay_attempt = if managed_gateway_timeout {
        retry_number
    } else {
        retry_count
    };
    let Some(delay) = model_retry_delay(&err, delay_attempt) else {
        return Err(err);
    };
    let retry_after = err.retry_after();

    let post_turn = matches!(phase, Some(CompactionPhase::PostTurn));
    if turn_context
        .config
        .features
        .enabled(Feature::UnboundedConnectionRetries)
        && !managed_gateway
        && !post_turn
        && matches!(err.details(), CodexErrorDetails::ConnectionFailed(_))
        && !turn_context.session_source.is_internal()
        && !turn_context.provider.info().is_amazon_bedrock()
    {
        let retry_delay = err.server_retry_delay().unwrap_or_else(|| {
            connection_backoff(retry_state.connection_retries.saturating_add(1))
        });
        warn!(
            turn_id = %turn_context.sub_id,
            error = %err,
            ?retry_delay,
            "stream connection failed; waiting to retry"
        );
        sess.notify_stream_error(turn_context, "Reconnecting... waiting for network", err)
            .await;
        retry_state.connection_retries = retry_state.connection_retries.saturating_add(1);
        codex_client::record_retry!(retry_state.connection_retries, retry_delay, operation);
        tokio::time::sleep(retry_delay).await;
        return Ok(());
    }

    let requires_http_fallback = !managed_gateway && err.requires_http_fallback();
    let switched = !managed_gateway && (requires_http_fallback || retry_state.retries >= max_retries)
        && client_session.try_switch_fallback_transport(&turn_context.session_telemetry, &err);
    if switched {
        // Changing transport must not bypass the server's retry deadline.
        if let Some(retry_after) = retry_after {
            tokio::time::sleep_until(retry_after.deadline()).await;
        }
        sess.send_event(
            turn_context,
            EventMsg::Warning(WarningEvent {
                message: format!("Falling back from WebSockets to HTTPS transport. {err:#}"),
            }),
        )
        .await;
    }
    // Another request can already have switched this session to HTTP.
    if switched || requires_http_fallback {
        retry_state.retries = 0;
        return Ok(());
    }

    if retries_for_limit < max_retries {
        let now = Instant::now();
        let retry_at = retry_after.map(RetryAfter::deadline).unwrap_or(now + delay);
        let delay = retry_at.saturating_duration_since(now);
        if empty_timeout && !retry_state.empty_stream.schedule_retry(retry_at) {
            return Err(err);
        }
        if pc_timeout {
            retry_state.pc_timeout_retries = retry_number;
        } else {
            retry_state.retries = retry_count;
        }
        log_retry(
            request,
            turn_context,
            &err,
            retry_number,
            max_retries,
            delay,
        );

        // Keep quick reconnects quiet. Explain long server-directed waits before sleeping.
        let first_websocket_retry =
            retry_count == 1 && sess.services.model_client.responses_websocket_enabled();
        let long_first_wait =
            first_websocket_retry && should_report_first_websocket_retry(&err, delay);
        if empty_timeout {
            let visible_deadline = (Utc::now() + delay).to_rfc3339();
            let message = format!(
                "Reconnecting... {retry_number}/{max_retries} (empty stream, retry at {visible_deadline})"
            );
            sess.notify_stream_error(turn_context, message, err).await;
        } else if pc_timeout {
            if retry_number > SILENT_TIMEOUT_RETRIES {
                let attempt = retry_number - SILENT_TIMEOUT_RETRIES;
                let max = max_retries - SILENT_TIMEOUT_RETRIES;
                let visible_deadline = (chrono::Utc::now() + delay).to_rfc3339();
                let message = format!("Reconnecting... {attempt}/{max} (HTTP 504, retry at {visible_deadline})");
                sess.notify_stream_error(turn_context, message, err).await;
            }
        } else if long_first_wait && matches!(err.details(), CodexErrorDetails::ServerOverloaded) {
            // The normal disconnect notice retains HTTP 429, but loses typed overloads.
            sess.send_event(
                turn_context,
                EventMsg::StreamError(StreamErrorEvent {
                    message: format!("Reconnecting... {retry_count}/{max_retries}"),
                    codex_error_info: Some(err.to_codex_protocol_error()),
                    additional_details: Some(err.to_string()),
                }),
            )
            .await;
        } else if !first_websocket_retry || long_first_wait
            || cfg!(debug_assertions)
            || is_windows_loopback_connect_timeout(turn_context, &err)
        {
            sess.notify_stream_error(
                turn_context,
                format!("Reconnecting... {retry_number}/{max_retries}"),
                err,
            )
            .await;
        }
        codex_client::record_retry!(retry_number, delay, operation);
        tokio::time::sleep_until(retry_at).await;
        return Ok(());
    }

    sess.services
        .thread_extension_data
        .insert(ExhaustedResponseRetry {
            turn_id: turn_context.sub_id.clone(),
            retry_at: retry_after.map(RetryAfter::deadline),
        });
    Err(err)
}

pub(crate) fn is_windows_loopback_connect_timeout(turn: &TurnContext, err: &CodexErr) -> bool {
    use std::error::Error;
    use std::io::ErrorKind;

    let provider = turn.provider.info();
    if !cfg!(windows) || provider.name != MANAGED_GATEWAY_PROVIDER {
        return false;
    }
    let CodexErrorDetails::ConnectionFailed(failure) = err.details() else {
        return false;
    };
    let Some(url) = provider
        .base_url
        .as_deref()
        .and_then(|base| url::Url::parse(base).ok())
    else {
        return false;
    };
    // 内置模型网关绑定 IPv4 回环。只识别建连超时，避免把云端响应超时归因于防火墙。
    if url.host() != Some(url::Host::Ipv4(std::net::Ipv4Addr::LOCALHOST))
        || !failure.source.is_connect()
    {
        return false;
    }
    let mut cause = failure.source.source();
    while let Some(error) = cause {
        if let Some(io) = error.downcast_ref::<std::io::Error>()
            && io.kind() == ErrorKind::TimedOut
        {
            return true;
        }
        cause = error.source();
    }
    failure.source.is_timeout()
}

// 本机网关已按响应状态、重试提示和回合预算处理 502/503。外层再次采样会重跑整组重试。
// 仅拦截已确认的云端错误。连接重置和普通 504 继续走原有恢复路径。
fn gateway_finished_retries(error: &CodexErr) -> bool {
    let CodexErrorDetails::UnexpectedStatus(response) = error.details() else {
        return false;
    };
    if !matches!(
        response.status,
        StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE | StatusCode::GATEWAY_TIMEOUT
    ) {
        return false;
    }
    let Some(url) = response.url.as_deref().and_then(|url| url::Url::parse(url).ok()) else {
        return false;
    };
    if url.scheme() != "http" || url.host_str() != Some("127.0.0.1")
        || !url.path().ends_with("/v1/responses")
    {
        return false;
    }
    let body = serde_json::from_str::<serde_json::Value>(&response.body);
    if body.as_ref().is_ok_and(|value| {
        value["error"]["type"] == "local_gateway_error"
            && value["error"]["code"] == "image_recovery_unconfirmed"
    }) {
        return true;
    }
    if response.status == StatusCode::GATEWAY_TIMEOUT {
        return body.is_ok_and(|value| {
            value["error"]["code"] == "upstream_timeout"
                && value["error"]["message"]
                    == "image preparation exceeded the upstream wait budget"
        });
    }
    !body.is_ok_and(|value| value["error"]["type"] == "local_gateway_error")
}

pub(crate) fn is_managed_gateway_timeout(provider_name: &str, err: &CodexErr) -> bool {
    provider_name == MANAGED_GATEWAY_PROVIDER
        && matches!(err.details(), CodexErrorDetails::UnexpectedStatus(response)
            if response.status == http::StatusCode::GATEWAY_TIMEOUT)
}

fn should_report_first_websocket_retry(err: &CodexErr, delay: Duration) -> bool {
    err.retry_after().is_some()
        && delay >= LONG_RETRY_WAIT
        && match err.details() {
            CodexErrorDetails::ServerOverloaded => true,
            CodexErrorDetails::RetryLimit(limit) => limit.status == StatusCode::TOO_MANY_REQUESTS,
            _ => false,
        }
}

fn log_retry(
    request: ResponsesStreamRequest,
    turn_context: &TurnContext,
    err: &CodexErr,
    retries: u64,
    max_retries: u64,
    delay: Duration,
) {
    let error_kind: &'static str = CodexErrKind::from(err).into();
    warn!(
        turn_id = %turn_context.sub_id,
        ?request,
        retries,
        max_retries,
        ?delay,
        error_kind,
        http_status_code = err.http_status_code_value(),
        "retrying response stream"
    );
}
