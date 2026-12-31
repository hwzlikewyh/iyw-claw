use std::{future::Future, time::Duration};

use crate::acp::runtime_observation::RetryProgress;
use axum::http::{header::RETRY_AFTER, HeaderMap, Method, StatusCode};
use rand::Rng;
use reqwest::{Client, Response, Url};
use tokio::time::{sleep_until, timeout_at, Instant};

use super::{
    auth,
    diagnostics::CloudAttempt,
    error::GatewayError,
    error_response::{self, BalanceCheckFailed},
    limits::HEADER_TIMEOUT,
    retry_progress::RetryTurn,
    spool::UploadBody,
};

const MAX_RETRIES: u32 = 10;
const MAX_POINTS_RETRIES: u32 = 2;
const MAX_TRANSIENT_RETRIES: u32 = 1;
const MAX_BACKOFF: Duration = Duration::from_secs(15);
const JITTER_MS: u64 = 400;
const BACKOFF_STEP_SECS: u64 = 2;

pub(super) struct CloudRequest<'a> {
    pub client: &'a Client,
    pub method: Method,
    pub target: Url,
    pub headers: HeaderMap,
    pub token: &'a str,
    pub scope: auth::AccountScope,
    pub content_length: u64,
    pub retry_turn: Option<RetryTurn>,
}

impl CloudRequest<'_> {
    pub(super) async fn send(
        &self,
        body: UploadBody,
        path: &str,
    ) -> Result<Response, GatewayError> {
        let deadline = Instant::now() + HEADER_TIMEOUT;
        let mut previous_delay = Duration::ZERO;
        let mut remaining_limit = max_retries(&self.method, path);
        let mut can_recover_image = true;
        for attempt in 1..=remaining_limit {
            let started = Instant::now();
            let response = self.send_once(body.open(), deadline).await?;
            let elapsed = started.elapsed();
            let response = error_response::inspect(response, deadline, can_recover_image).await;
            if self.forward_response_timeout(path, response.status()) {
                tracing::warn!(target: "model_gateway", attempt, elapsed_ms = elapsed.as_millis() as u64,
                    "forwarding final Fusion upstream timeout without another gateway retry");
                return Ok(response);
            }
            // 交替出现的 502、503 和 504 也共用本次请求的重试上限。
            remaining_limit = remaining_limit.min(retry_limit(&response));
            if attempt > remaining_limit {
                return Ok(response);
            }
            let Some(delay) = retry_delay(&response, attempt, previous_delay) else {
                return Ok(response);
            };
            // 余额查询先于模型调用。只要有一次执行状态不明，后续就不能再补发原图。
            can_recover_image &= response.extensions().get::<BalanceCheckFailed>().is_some();
            let progress = RetryProgress {
                attempt: Some(attempt),
                max_attempts: Some(remaining_limit),
                reason: Some(super::diagnostics::retry_reason(&response, elapsed)),
                retry_at: Some(chrono::Utc::now() + delay),
            };
            if !self
                .wait_for_retry(&response, progress, (delay, deadline))
                .await
            {
                return Ok(response);
            }
            previous_delay = delay;
        }
        // 最后一次上传使用完即可释放暂存额度，无需持有到云端返回响应头。
        let response = self
            .send_once(async move { body.open().await }, deadline)
            .await?;
        Ok(error_response::inspect(response, deadline, can_recover_image).await)
    }

    // Fusion 已完成本轮上游选择，最终 504 交给星河按具体错误处理。
    fn forward_response_timeout(&self, path: &str, status: StatusCode) -> bool {
        status == StatusCode::GATEWAY_TIMEOUT
            && path == "/v1/responses"
            && self.headers.contains_key("x-codex-turn-metadata")
    }

    pub(super) async fn send_recovered(
        &self,
        body: UploadBody,
        deadline: Instant,
    ) -> Result<Response, GatewayError> {
        let response = self.send_once(body.open(), deadline).await?;
        Ok(error_response::inspect(response, deadline, false).await)
    }

    async fn wait_for_retry(
        &self,
        response: &Response,
        progress: RetryProgress,
        (delay, deadline): (Duration, Instant),
    ) -> bool {
        let wake = Instant::now() + delay;
        if wake >= deadline {
            return false;
        }
        let attempt = progress.attempt;
        let limit = progress.max_attempts;
        if let Some(turn) = &self.retry_turn {
            if !turn.notify(progress).await {
                return false;
            }
        }
        tracing::warn!(target: "model_gateway", phase = "cloud_retry",
            status = response.status().as_u16(), retry = attempt,
            max_retries = limit, delay_ms = delay.as_millis() as u64,
            point_error_code = response.extensions().get::<super::error_response::PointError>().map(|error| error.0),
            "retrying cloud model request after upstream error");
        sleep_until(wake).await;
        if Instant::now() >= deadline {
            return false;
        }
        match &self.retry_turn {
            Some(turn) => turn.active().await,
            None => true,
        }
    }

    async fn send_once(
        &self,
        upload: impl Future<Output = Result<reqwest::Body, GatewayError>>,
        deadline: Instant,
    ) -> Result<Response, GatewayError> {
        let diagnostic = CloudAttempt::new(&self.target);
        let sending = async {
            let body = upload.await?;
            self.scope.check(self.token)?;
            if let Some(turn) = &self.retry_turn {
                turn.check_route().await?;
            }
            self.client
                .request(self.method.clone(), self.target.clone())
                .headers(self.headers.clone())
                .header("token", self.token)
                .header("x-iyw-native-vision", "true")
                .header("accept-encoding", "identity")
                .header("content-length", self.content_length)
                .body(body)
                .send()
                .await
                .map_err(|error| {
                    diagnostic.failed(&error);
                    GatewayError::cloud(error)
                })
        };
        let response = timeout_at(deadline, sending).await.map_err(|_| {
            diagnostic.timed_out();
            GatewayError {
                status: StatusCode::GATEWAY_TIMEOUT,
                code: "cloud_gateway_timeout",
                message: "Cloud model response headers timed out",
            }
        })??;
        diagnostic.responded(&response);
        Ok(response)
    }
}

fn retry_limit(response: &Response) -> u32 {
    if response
        .extensions()
        .get::<super::error_response::FileInputError>()
        .is_some()
    {
        return 0;
    }
    if let Some(error) = response
        .extensions()
        .get::<super::error_response::PointError>()
    {
        return match error.0 {
            "points_balance_unavailable" => MAX_POINTS_RETRIES,
            _ => 0,
        };
    }
    match response.status() {
        StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE => MAX_TRANSIENT_RETRIES,
        _ => MAX_RETRIES,
    }
}

fn max_retries(method: &Method, path: &str) -> u32 {
    let path = path.strip_prefix("/anthropic").unwrap_or(path);
    if method == Method::POST
        && matches!(
            path,
            "/v1/responses"
                | "/v1/responses/compact"
                | "/v1/chat/completions"
                | "/v1/messages"
                | "/v1/messages/count_tokens"
        )
    {
        MAX_RETRIES
    } else {
        0
    }
}

fn retry_delay(response: &Response, attempt: u32, previous: Duration) -> Option<Duration> {
    if response
        .headers()
        .get("x-should-retry")
        .is_some_and(|value| value == "false")
    {
        return None;
    }
    if !matches!(
        response.status(),
        StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE | StatusCode::GATEWAY_TIMEOUT
    ) {
        return None;
    }
    let base = Duration::from_secs(1 + u64::from(attempt - 1) * BACKOFF_STEP_SECS);
    let jitter = Duration::from_millis(rand::thread_rng().gen_range(0..=JITTER_MS));
    let minimum = response
        .headers()
        .get(RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(retry_after)
        .unwrap_or_default();
    if minimum > MAX_BACKOFF {
        return None;
    }
    let delay = base.max(minimum).saturating_add(jitter).min(MAX_BACKOFF);
    Some(delay.max(previous))
}

fn retry_after(value: &str) -> Option<Duration> {
    if let Ok(seconds) = value.trim().parse::<u64>() {
        return Some(Duration::from_secs(seconds));
    }
    let date = chrono::DateTime::parse_from_rfc2822(value.trim()).ok()?;
    Some(
        (date.to_utc() - chrono::Utc::now())
            .to_std()
            .unwrap_or_default(),
    )
}
