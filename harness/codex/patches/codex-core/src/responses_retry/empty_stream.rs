use crate::client_common::ResponseEvent;
use crate::client_common::SamplingStream;
use crate::session::turn_context::TurnContext;

#[derive(Default)]
pub(crate) struct EmptyStream {
    waiting: bool,
}

impl EmptyStream {
    pub(crate) fn opened(&mut self, turn: &TurnContext, stream: &SamplingStream) {
        let provider = turn.provider.info();
        self.waiting = provider.name == super::MANAGED_GATEWAY_PROVIDER
            && !provider.supports_websockets
            && !turn.session_source.is_internal()
            && stream
                .upstream_request_id
                .as_deref()
                .is_some_and(|id| !id.trim().is_empty())
            && provider.base_url.as_deref().is_some_and(local_gateway);
    }

    pub(crate) fn observe(&mut self, event: &ResponseEvent) {
        self.waiting = self.waiting
            && matches!(
                event,
                ResponseEvent::Created { .. }
                    | ResponseEvent::ServerModel(_)
                    | ResponseEvent::ModelVerifications(_)
                    | ResponseEvent::ServerReasoningIncluded(_)
                    | ResponseEvent::RateLimits(_)
                    | ResponseEvent::ModelsEtag(_)
            );
    }

    pub(crate) fn stop(&mut self) {
        self.waiting = false;
    }

    pub(super) fn take_retry(&mut self) -> bool {
        std::mem::take(&mut self.waiting)
    }
}

fn local_gateway(base: &str) -> bool {
    url::Url::parse(base).is_ok_and(|url| {
        url.scheme() == "http"
            && url.host() == Some(url::Host::Ipv4(std::net::Ipv4Addr::LOCALHOST))
            && url.path().trim_end_matches('/').ends_with("/v1")
    })
}
