use super::super::local;
use iyw_claw_lib::{
    acp::{EventBusMetrics, EventEnvelope},
    server_runtime::Desktop,
    web::{
        shutdown::ShutdownSignal,
        ws_attach::{self, DetachReason, ServerMsg},
    },
};
use serde_json::Value;
use std::{sync::{atomic::Ordering, Arc}, time::Duration};
use tokio::{
    runtime::Handle,
    sync::broadcast::{error::{RecvError, TryRecvError}, Receiver},
};

// 无事件时定期让调用者检查是否需要刷新快照。有消息时广播立即唤醒等待者。
const IDLE_WAKE: Duration = Duration::from_secs(1);

pub(super) struct Subscription {
    runtime: Handle,
    metrics: Arc<EventBusMetrics>,
    shutdown: Arc<ShutdownSignal>,
    receiver: Option<Receiver<Arc<EventEnvelope>>>,
    first: Option<ServerMsg>,
}

impl Subscription {
    pub(super) fn attach(
        host: &Desktop,
        (subscription, connection): (&str, &str),
        since: Option<u64>,
    ) -> Result<Self, String> {
        let state = host.state.clone();
        let subscription_id = subscription.to_owned();
        let connection = connection.to_owned();
        local::invoke(host, ("attach", super::CONNECT_TIMEOUT), async move {
            let metrics = state.acp_event_bus.metrics().clone();
            let result = ws_attach::handle_attach(
                &state.connection_manager,
                &metrics,
                subscription_id.clone(),
                connection,
                since,
            ).await;
            let (first, receiver) = match result {
                Ok(outcome) => (outcome.initial_msg, Some(outcome.receiver)),
                Err(reason) => (ServerMsg::Detached { subscription_id, reason }, None),
            };
            Ok(Self {
                runtime: Handle::current(),
                shutdown: state.web_server_state.shutdown_signal(),
                metrics,
                receiver,
                first: Some(first),
            })
        })
    }

    pub(super) async fn wait(&mut self, id: &str) -> Result<bool, String> {
        if self.first.is_some() {
            return Ok(true);
        }
        let receiver = self.receiver.as_mut().ok_or("实时通道已关闭")?;
        if self.shutdown.is_triggered() {
            self.first = Some(self.detached(id, DetachReason::ServerShutdown));
            return Ok(true);
        }
        let pending = {
            let _enter = self.runtime.enter();
            tokio::time::timeout(IDLE_WAKE, receiver.recv())
        };
        let Ok(result) = pending.await else { return Ok(false) };
        self.first = Some(match result {
            Ok(envelope) => ServerMsg::Event { subscription_id: id.to_owned(), envelope },
            Err(RecvError::Closed) => self.detached(id, DetachReason::ConnectionGone),
            Err(RecvError::Lagged(_)) => self.detached(id, DetachReason::Lagged),
        });
        Ok(true)
    }

    fn detached(&mut self, id: &str, reason: DetachReason) -> ServerMsg {
        self.receiver = None;
        if matches!(reason, DetachReason::Lagged) {
            self.metrics.forwarder_lagged_count.fetch_add(1, Ordering::Relaxed);
        }
        ServerMsg::Detached { subscription_id: id.to_owned(), reason }
    }

    pub(super) fn next(&mut self, id: &str) -> Result<Option<(Value, usize)>, String> {
        let message = match self.first.take() {
            Some(first) => first,
            None => {
                let Some(receiver) = &mut self.receiver else { return Ok(None) };
                match receiver.try_recv() {
                    Ok(envelope) => ServerMsg::Event { subscription_id: id.to_owned(), envelope },
                    Err(TryRecvError::Empty) => return Ok(None),
                    Err(TryRecvError::Lagged(_)) => self.detached(id, DetachReason::Lagged),
                    Err(TryRecvError::Closed) => self.detached(id, DetachReason::ConnectionGone),
                }
            }
        };
        local::bounded_value("attach", message).map(Some)
    }
}
