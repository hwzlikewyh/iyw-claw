use crate::client_common::ResponseEvent;
use crate::client_common::SamplingStream;
use crate::session::turn_context::TurnContext;
use codex_protocol::error::CodexErr;
use std::time::Duration;
use tokio::time::Instant;

// 与 Fusion 的 maxFirstContentWait 对齐，仅限制空流补试的发起时间。
const RETRY_WINDOW: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
pub(crate) enum EmptyStream {
    #[default]
    Closed,
    WaitingSince(Instant),
    RetryBefore(Instant),
}

impl EmptyStream {
    pub(crate) fn begin_request(&mut self) -> Result<Instant, CodexErr> {
        let now = Instant::now();
        // 倒计时结束后还要重新准备请求，真正发送前再次检查。
        if let Self::RetryBefore(deadline) = std::mem::take(self)
            && now >= deadline
        {
            tracing::warn!("empty stream retry expired before dispatch");
            return Err(CodexErr::Stream("upstream_timeout".into()));
        }
        Ok(now)
    }

    pub(crate) fn opened(&mut self, turn: &TurnContext, stream: &SamplingStream, started: Instant) {
        let provider = turn.provider.info();
        if provider.name == super::MANAGED_GATEWAY_PROVIDER
            && !provider.supports_websockets
            && !turn.session_source.is_internal()
            && stream
                .upstream_request_id
                .as_deref()
                .is_some_and(|id| !id.trim().is_empty())
            && provider.base_url.as_deref().is_some_and(local_gateway)
        {
            *self = Self::WaitingSince(started);
        }
    }

    pub(crate) fn observe(&mut self, event: &ResponseEvent) {
        if !matches!(
            event,
            ResponseEvent::Created { .. }
                | ResponseEvent::ServerModel(_)
                | ResponseEvent::ModelVerifications(_)
                | ResponseEvent::ServerReasoningIncluded(_)
                | ResponseEvent::RateLimits(_)
                | ResponseEvent::ModelsEtag(_)
        ) {
            self.stop();
        }
    }

    pub(crate) fn stop(&mut self) {
        *self = Self::Closed;
    }

    pub(super) fn schedule_retry(&mut self, retry_at: Instant) -> bool {
        let Self::WaitingSince(started) = std::mem::take(self) else {
            return false;
        };
        let deadline = started + RETRY_WINDOW;
        let now = Instant::now();
        if now.max(retry_at) >= deadline {
            tracing::warn!(
                elapsed_ms = now.saturating_duration_since(started).as_millis(),
                backoff_ms = retry_at.saturating_duration_since(now).as_millis(),
                "empty stream retry window exhausted"
            );
            return false;
        }
        *self = Self::RetryBefore(deadline);
        true
    }
}

fn local_gateway(base: &str) -> bool {
    url::Url::parse(base).is_ok_and(|url| {
        url.scheme() == "http"
            && url.host() == Some(url::Host::Ipv4(std::net::Ipv4Addr::LOCALHOST))
            && url.path().trim_end_matches('/').ends_with("/v1")
    })
}
