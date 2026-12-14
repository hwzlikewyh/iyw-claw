use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use std::sync::OnceLock;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::Ordering;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use codex_analytics::AnalyticsEventsClient;
use codex_app_server_protocol::ClientResponsePayload;
use codex_app_server_protocol::JSONRPCErrorError;
use codex_app_server_protocol::RequestId;
use codex_app_server_protocol::Result;
use codex_app_server_protocol::ServerNotification;
use codex_app_server_protocol::ServerNotificationEnvelope;
use codex_app_server_protocol::ServerRequest;
use codex_app_server_protocol::ServerRequestPayload;
use codex_app_server_protocol::ServerRequestResolvedNotification;
use codex_app_server_protocol::ServerResponse;
use codex_diagnostics::Gauge;
use codex_diagnostics::GaugeGuard;
use codex_otel::span_w3c_trace_context;
use codex_protocol::ThreadId;
use codex_protocol::protocol::W3cTraceContext;
use codex_protocol::request_permissions::RequestPermissionsResponse;
use futures::FutureExt;
use futures::future::Shared;
use tokio::sync::Mutex;
use tokio::sync::Semaphore;
use tokio::sync::SemaphorePermit;
use tokio::sync::mpsc;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use tracing::Instrument;
use tracing::Span;
use tracing::warn;

use crate::error_code::internal_error;
use crate::server_request_error::TURN_TRANSITION_PENDING_REQUEST_ERROR_REASON;
pub(crate) use codex_app_server_transport::ConnectionId;
pub(crate) use codex_app_server_transport::OutgoingError;
pub(crate) use codex_app_server_transport::OutgoingMessage;
pub(crate) use codex_app_server_transport::OutgoingResponse;
pub(crate) use codex_app_server_transport::QueuedOutgoingMessage;



pub(crate) type ClientRequestResult = std::result::Result<Result, JSONRPCErrorError>;

static IN_FLIGHT_REQUESTS: Gauge = Gauge::new("app.requests.in_flight");
static PENDING_SERVER_REQUESTS: Gauge = Gauge::new("app.server_requests.pending");

#[path = "account_notifications.rs"]
mod account_notifications;
pub(crate) use account_notifications::AccountNotification;

#[path = "user_verification_auth.rs"]
mod user_verification_auth;

/// Stable identifier for a client request scoped to a transport connection.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct ConnectionRequestId {
    pub(crate) connection_id: ConnectionId,
    pub(crate) request_id: RequestId,
}

/// Trace data and cancellation state retained until an incoming request's final response or error.
#[derive(Clone)]
pub(crate) struct RequestContext {
    request_id: ConnectionRequestId,
    pub(crate) cancellation: tokio_util::sync::CancellationToken,
    cancellation_scope: RequestCancellationScope,
    is_process_request: bool,
    span: Span,
    parent_trace: Option<W3cTraceContext>,
    _diagnostics_guard: Arc<GaugeGuard>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RequestCancellationScope {
    Unavailable,
    UserVerification,
    ThreadSample,
    ThreadSearch,
    ThreadSearchStream,
}

impl RequestContext {
    pub(crate) fn new(
        request_id: ConnectionRequestId,
        method: &str,
        span: Span,
        parent_trace: Option<W3cTraceContext>,
    ) -> Self {
        Self {
            request_id,
            cancellation: tokio_util::sync::CancellationToken::new(),
            is_process_request: matches!(
                method,
                "process/spawn" | "process/writeStdin" | "process/resizePty" | "process/kill"
            ),
            cancellation_scope: match method {
                "userVerification/status"
                | "userVerification/enroll"
                | "userVerification/delete"
                | "userVerification/verify" => RequestCancellationScope::UserVerification,
                "thread/sample" => RequestCancellationScope::ThreadSample,
                "thread/search" => RequestCancellationScope::ThreadSearch,
                "thread/search/stream" => RequestCancellationScope::ThreadSearchStream,
                _ => RequestCancellationScope::Unavailable,
            },
            span,
            parent_trace,
            _diagnostics_guard: Arc::new(IN_FLIGHT_REQUESTS.track()),
        }
    }

    pub(crate) fn request_trace(&self) -> Option<W3cTraceContext> {
        span_w3c_trace_context(&self.span).or_else(|| self.parent_trace.clone())
    }

    pub(crate) fn span(&self) -> Span {
        self.span.clone()
    }

    fn record_turn_id(&self, turn_id: &str) {
        self.span.record("turn.id", turn_id);
    }
}

#[derive(Debug)]
pub(crate) enum OutgoingEnvelope {
    ToConnection {
        connection_id: ConnectionId,
        message: OutgoingMessage,
        write_complete_tx: Option<oneshot::Sender<()>>,
    },
    Broadcast {
        message: OutgoingMessage,
    },
}

pub(crate) enum NotificationTarget {
    Broadcast,
    Connection(ConnectionId),
}

/// Sends messages to the client and manages request callbacks.
pub(crate) struct OutgoingMessageSender {
    verification_auth: OnceLock<Arc<codex_login::AuthManager>>,
    verification_connections: Mutex<HashSet<ConnectionId>>,
    human_approval_connections: Mutex<HashSet<ConnectionId>>,
    replay_connections: Mutex<HashMap<ConnectionId, Arc<ReplayConnection>>>,
    next_server_request_id: AtomicI64,
    sender: mpsc::Sender<OutgoingEnvelope>,
    process_reply_sender: mpsc::Sender<OutgoingEnvelope>,
    request_id_to_callback: Mutex<HashMap<RequestId, PendingCallbackEntry>>,
    /// Incoming requests that are still waiting on a final response or error.
    /// We keep them here because this is where responses, errors, and
    /// disconnect cleanup all get handled.
    request_contexts: Mutex<HashMap<ConnectionRequestId, RequestContext>>,
    analytics_events_client: AnalyticsEventsClient,
}

struct ReplayConnection {
    // Keep the last receipt on the connection, rather than the replay task: a
    // replacement listener must not bypass a write its predecessor queued.
    pending: StdMutex<Option<Shared<oneshot::Receiver<()>>>>,
    turn: Semaphore,
    disconnect: CancellationToken,
}

impl ReplayConnection {
    async fn acquire_turn(&self) -> Option<SemaphorePermit<'_>> {
        tokio::select! {
            biased;
            _ = self.disconnect.cancelled() => None,
            permit = self.turn.acquire() => permit.ok(),
        }
    }

    async fn wait_pending(&self) -> bool {
        let receipt = self
            .pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let Some(receipt) = receipt else {
            return !self.disconnect.is_cancelled();
        };
        tokio::select! {
            biased;
            _ = self.disconnect.cancelled() => {}
            _ = receipt => {}
        };
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        // A dropped physical-write receipt can mean either encoding rejection
        // or a message retained for reconnect. In either case it has left the
        // bounded connection queue; only logical disconnect ends the replay.
        !self.disconnect.is_cancelled()
    }
}

#[derive(Clone)]
pub(crate) struct ThreadScopedOutgoingMessageSender {
    outgoing: Arc<OutgoingMessageSender>,
    connection_ids: Arc<Vec<ConnectionId>>,
    thread_id: ThreadId,
}

struct PendingCallbackEntry {
    human_approval_recipients: HashSet<ConnectionId>,
    verification_owner: Option<ConnectionId>,
    verification_auth_revision: Option<u64>,
    verification_identity: Option<user_verification_auth::Identity>,
    callback: oneshot::Sender<ClientRequestResult>,
    thread_id: Option<ThreadId>,
    request: ServerRequest,
    _diagnostics_guard: GaugeGuard,
}

impl ThreadScopedOutgoingMessageSender {
    pub(crate) fn new(
        outgoing: Arc<OutgoingMessageSender>,
        connection_ids: Vec<ConnectionId>,
        thread_id: ThreadId,
    ) -> Self {
        Self {
            outgoing,
            connection_ids: Arc::new(connection_ids),
            thread_id,
        }
    }

    pub(crate) async fn send_request(
        &self,
        payload: ServerRequestPayload,
    ) -> (RequestId, oneshot::Receiver<ClientRequestResult>) {
        self.outgoing
            .send_request_to_connections(
                Some(self.connection_ids.as_slice()),
                payload,
                Some(self.thread_id),
            )
            .await
    }

    pub(crate) fn track_effective_permissions_approval_response(
        &self,
        request_id: RequestId,
        response: RequestPermissionsResponse,
    ) {
        self.outgoing
            .analytics_events_client
            .track_effective_permissions_approval_response(
                now_unix_timestamp_ms(),
                request_id,
                response,
            );
    }

    pub(crate) fn track_realtime_session_updated(&self, realtime_session_id: String) {
        self.outgoing
            .analytics_events_client
            .track_realtime_session_updated(self.thread_id.to_string(), realtime_session_id);
    }

    pub(crate) async fn send_server_notification(&self, notification: ServerNotification) {
        self.outgoing
            .analytics_events_client
            .track_notification(&notification);
        if self.connection_ids.is_empty() {
            return;
        }
        self.outgoing
            .send_server_notification_to_connections(self.connection_ids.as_slice(), notification)
            .await;
    }

    pub(crate) async fn send_global_server_notification(&self, notification: ServerNotification) {
        self.outgoing.send_server_notification(notification).await;
    }

    pub(crate) async fn withdraw_prompt(&self, request_id: &RequestId) {
        self.outgoing.take_request_callback(request_id).await;
        // A racing permission reply can have taken the callback without recording
        // a decision. The analytics reducer closes a review only once.
        self.outgoing
            .analytics_events_client
            .track_server_request_aborted(now_unix_timestamp_ms(), request_id.clone());
    }

    pub(crate) async fn resolve_server_request(&self, request_id: RequestId) {
        self.outgoing.cancel_request(&request_id).await;
        self.send_server_notification(ServerNotification::ServerRequestResolved(
            ServerRequestResolvedNotification {
                thread_id: self.thread_id.to_string(),
                request_id,
            },
        ))
        .await;
    }

    pub(crate) async fn abort_pending_server_requests(&self) {
        self.outgoing
            .cancel_requests_for_thread(
                self.thread_id,
                Some({
                    let mut error = internal_error(
                        "client request resolved because the turn state was changed",
                    );
                    error.data = Some(serde_json::json!({
                        "reason": TURN_TRANSITION_PENDING_REQUEST_ERROR_REASON,
                    }));
                    error
                }),
            )
            .await
    }

    pub(crate) async fn send_response<T>(&self, request_id: ConnectionRequestId, response: T)
    where
        T: Into<ClientResponsePayload>,
    {
        self.outgoing.send_response(request_id, response).await;
    }
}

impl OutgoingMessageSender {
    pub(crate) fn new(
        sender: mpsc::Sender<OutgoingEnvelope>,
        analytics_events_client: AnalyticsEventsClient,
    ) -> Self {
        Self {
            verification_auth: OnceLock::new(),
            verification_connections: Mutex::new(HashSet::new()),
            human_approval_connections: Mutex::new(HashSet::new()),
            replay_connections: Mutex::new(HashMap::new()),
            next_server_request_id: AtomicI64::new(0),
            process_reply_sender: sender.clone(),
            sender,
            request_id_to_callback: Mutex::new(HashMap::new()),
            request_contexts: Mutex::new(HashMap::new()),
            analytics_events_client,
        }
    }

    pub(crate) fn with_process_reply_sender(
        mut self,
        sender: mpsc::Sender<OutgoingEnvelope>,
    ) -> Self {
        self.process_reply_sender = sender;
        self
    }

    pub(crate) async fn register_request_context(&self, request_context: RequestContext) {
        let mut request_contexts = self.request_contexts.lock().await;
        if request_contexts
            .insert(request_context.request_id.clone(), request_context)
            .is_some()
        {
            warn!("replaced unresolved request context");
        }
    }

    pub(crate) async fn cancel_user_verification_request(&self, request_id: &ConnectionRequestId) {
        let contexts = self.request_contexts.lock().await;
        if let Some(context) = contexts.get(request_id)
            && context.cancellation_scope == RequestCancellationScope::UserVerification
        {
            context.cancellation.cancel();
        }
    }

    pub(crate) async fn cancel_thread_sample_request(&self, request_id: &ConnectionRequestId) {
        let contexts = self.request_contexts.lock().await;
        if let Some(context) = contexts.get(request_id)
            && context.cancellation_scope == RequestCancellationScope::ThreadSample
        {
            context.cancellation.cancel();
        }
    }

    /// Capture the exact target at ordered ingress; cancellation must not resolve a reused ID later.
    pub(crate) async fn search_cancellation_target(
        &self,
        request_id: &ConnectionRequestId,
        streaming: bool,
    ) -> Option<tokio_util::sync::CancellationToken> {
        let scope = if streaming {
            RequestCancellationScope::ThreadSearchStream
        } else {
            RequestCancellationScope::ThreadSearch
        };
        self.request_contexts
            .lock()
            .await
            .get(request_id)
            .filter(|context| context.cancellation_scope == scope)
            .map(|context| context.cancellation.clone())
    }

    pub(crate) async fn enable_human_approval_connection(&self, connection_id: ConnectionId) {
        self.human_approval_connections
            .lock()
            .await
            .insert(connection_id);
    }

    pub(crate) async fn connection_initialized(&self, connection_id: ConnectionId) {
        self.replay_connections.lock().await.insert(
            connection_id,
            Arc::new(ReplayConnection {
                pending: StdMutex::new(None),
                turn: Semaphore::new(1),
                disconnect: CancellationToken::new(),
            }),
        );
    }

    pub(crate) async fn stop_connection_replays(&self, connection_id: ConnectionId) {
        let replay = self.replay_connections.lock().await.remove(&connection_id);
        if let Some(replay) = replay {
            replay.disconnect.cancel();
        }
    }

    pub(crate) async fn connection_closed(&self, connection_id: ConnectionId) {
        self.stop_connection_replays(connection_id).await;
        self.human_approval_connections
            .lock()
            .await
            .remove(&connection_id);
        self.disconnect_user_verification_connection(connection_id)
            .await;
        let mut request_contexts = self.request_contexts.lock().await;
        request_contexts.retain(|request_id, context| {
            if request_id.connection_id != connection_id {
                return true;
            }
            if matches!(
                context.cancellation_scope,
                RequestCancellationScope::ThreadSearch
                    | RequestCancellationScope::ThreadSearchStream
            ) {
                context.cancellation.cancel();
            }
            false
        });
    }

    pub(crate) async fn request_trace_context(
        &self,
        request_id: &ConnectionRequestId,
    ) -> Option<W3cTraceContext> {
        let request_contexts = self.request_contexts.lock().await;
        request_contexts
            .get(request_id)
            .and_then(RequestContext::request_trace)
    }

    pub(crate) async fn record_request_turn_id(
        &self,
        request_id: &ConnectionRequestId,
        turn_id: &str,
    ) {
        let request_contexts = self.request_contexts.lock().await;
        if let Some(request_context) = request_contexts.get(request_id) {
            request_context.record_turn_id(turn_id);
        }
    }

    async fn take_request_context(
        &self,
        request_id: &ConnectionRequestId,
    ) -> Option<RequestContext> {
        let mut request_contexts = self.request_contexts.lock().await;
        request_contexts.remove(request_id)
    }



    pub(crate) async fn send_request(
        &self,
        request: ServerRequestPayload,
    ) -> (RequestId, oneshot::Receiver<ClientRequestResult>) {
        self.send_request_to_connections(
            /*connection_ids*/ None, request, /*thread_id*/ None,
        )
        .await
    }

    fn next_request_id(&self) -> RequestId {
        RequestId::Integer(self.next_server_request_id.fetch_add(1, Ordering::Relaxed))
    }

    pub(crate) async fn send_request_to_connections(
        &self,
        connection_ids: Option<&[ConnectionId]>,
        request: ServerRequestPayload,
        thread_id: Option<ThreadId>,
    ) -> (RequestId, oneshot::Receiver<ClientRequestResult>) {
        let id = self.next_request_id();
        let outgoing_message_id = id.clone();
        let request = request.request_with_id(outgoing_message_id.clone());
        let user_verification = matches!(
            &request,
            ServerRequest::McpServerElicitationRequest { params, .. }
                if matches!(&params.request, codex_app_server_protocol::McpServerElicitationRequest::UserVerification { .. })
        );
        // Snapshot before waiting on eligibility or callback locks. A request cannot inherit
        // whichever account happens to be current after an unrelated operation releases a lock.
        let verification_auth_revision = user_verification
            .then(|| self.verification_auth_revision())
            .flatten();
        let verification_identity = user_verification
            .then(|| self.verification_identity())
            .flatten();
        let auth_changed = || {
            user_verification
                && (verification_auth_revision != self.verification_auth_revision()
                    || verification_identity != self.verification_identity())
        };
        let (tx_approve, rx_approve) = oneshot::channel();
        let human_connections;
        let connection_ids = if requires_human_approval(&request) {
            let eligible = self.human_approval_connections.lock().await;
            human_connections = connection_ids
                .unwrap_or_default()
                .iter()
                .copied()
                .filter(|id| eligible.contains(id))
                .collect::<Vec<_>>();
            if human_connections.is_empty() {
                return (outgoing_message_id, rx_approve);
            }
            Some(human_connections.as_slice())
        } else {
            connection_ids
        };
        // One app owns this ceremony. Reconnect and other subscribers cannot answer it.
        let verification_owner = if user_verification {
            let eligible = self.verification_connections.lock().await;
            connection_ids
                .and_then(|ids| ids.iter().find(|id| eligible.contains(*id)))
                .copied()
        } else {
            None
        };
        if user_verification && (verification_owner.is_none() || auth_changed()) {
            return (outgoing_message_id, rx_approve);
        }
        let connection_ids = if user_verification {
            verification_owner.as_ref().map(std::slice::from_ref)
        } else {
            connection_ids
        };
        {
            let mut request_id_to_callback = self.request_id_to_callback.lock().await;
            request_id_to_callback.insert(
                id,
                PendingCallbackEntry {
                    human_approval_recipients: if requires_human_approval(&request) {
                        connection_ids.unwrap_or_default().iter().copied().collect()
                    } else {
                        HashSet::new()
                    },
                    verification_owner,
                    verification_auth_revision,
                    verification_identity: verification_identity.clone(),
                    callback: tx_approve,
                    thread_id,
                    request: request.clone(),
                    _diagnostics_guard: PENDING_SERVER_REQUESTS.track(),
                },
            );
        }
        // Disconnect may finish its callback cleanup before registration acquires the lock.
        // Recheck afterward so that ordering cannot leave an orphaned verification callback.
        if let Some(owner) = verification_owner {
            let eligible = self.verification_connections.lock().await.contains(&owner);
            if !eligible || auth_changed() {
                self.request_id_to_callback
                    .lock()
                    .await
                    .remove(&outgoing_message_id);
                return (outgoing_message_id, rx_approve);
            }
        }

        let outgoing_message = OutgoingMessage::Request(request.clone());
        let send_result = match connection_ids {
            None => {
                self.sender
                    .send(OutgoingEnvelope::Broadcast {
                        message: outgoing_message,
                    })
                    .await
            }
            Some(connection_ids) => {
                let mut send_error = None;
                for connection_id in connection_ids {
                    if let Err(err) = self
                        .sender
                        .send(OutgoingEnvelope::ToConnection {
                            connection_id: *connection_id,
                            message: outgoing_message.clone(),
                            write_complete_tx: None,
                        })
                        .await
                    {
                        send_error = Some(err);
                        break;
                    } else {
                        self.analytics_events_client
                            .track_server_request(connection_id.0, request.clone());
                    }
                }
                match send_error {
                    Some(err) => Err(err),
                    None => Ok(()),
                }
            }
        };

        if let Err(err) = send_result {
            warn!("failed to send request {outgoing_message_id:?} to client: {err:?}");
            let mut request_id_to_callback = self.request_id_to_callback.lock().await;
            request_id_to_callback.remove(&outgoing_message_id);
        }
        (outgoing_message_id, rx_approve)
    }

    pub(crate) async fn replay_requests_to_connection(
        &self,
        connection_id: ConnectionId,
        requests: Vec<ServerRequest>,
    ) {
        let Some(replay) = self
            .replay_connections
            .lock()
            .await
            .get(&connection_id)
            .cloned()
        else {
            return;
        };
        for request in requests {
            let Some(_turn) = replay.acquire_turn().await else {
                return;
            };
            if !replay.wait_pending().await {
                return;
            }
            let permit = tokio::select! {
                biased;
                _ = replay.disconnect.cancelled() => return,
                permit = self.sender.reserve() => match permit {
                    Ok(permit) => permit,
                    Err(_) => return,
                },
            };
            let approval = requires_human_approval(&request);
            if approval {
                let eligible = tokio::select! {
                    biased;
                    _ = replay.disconnect.cancelled() => return,
                    eligible = self.human_approval_connections.lock() => eligible,
                };
                if !eligible.contains(&connection_id) {
                    continue;
                }
            }
            {
                let mut callbacks = tokio::select! {
                    biased;
                    _ = replay.disconnect.cancelled() => return,
                    callbacks = self.request_id_to_callback.lock() => callbacks,
                };
                let Some(entry) = callbacks.get_mut(request.id()) else {
                    continue;
                };
                if replay.disconnect.is_cancelled() {
                    return;
                }
                if approval {
                    entry.human_approval_recipients.insert(connection_id);
                }
                let (tx, receipt) = oneshot::channel();
                permit.send(OutgoingEnvelope::ToConnection {
                    connection_id,
                    message: OutgoingMessage::Request(request),
                    write_complete_tx: Some(tx),
                });
                *replay
                    .pending
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(receipt.shared());
            }
            if !replay.wait_pending().await {
                return;
            }
        }
    }

    pub(crate) async fn notify_client_response(
        &self,
        connection_id: ConnectionId,
        id: RequestId,
        result: Result,
    ) {
        let entry = self.take_connection_callback(connection_id, &id).await;

        match entry {
            Some((id, entry)) => {
                let completed_at_ms = now_unix_timestamp_ms();
                if entry.verification_owner.is_none()
                    && let Ok(response) = entry.request.response_from_result(result.clone())
                {
                    tracing::info!("<- response for {id:?}");
                    if !matches!(response, ServerResponse::PermissionsRequestApproval { .. }) {
                        self.analytics_events_client
                            .track_server_response(completed_at_ms, response);
                    }
                }
                if entry.callback.send(Ok(result)).is_err() {
                    warn!("could not notify callback for {id:?}: receiver dropped");
                }
            }
            None => {
                warn!("could not find callback for {id:?}");
            }
        }
    }

    pub(crate) async fn notify_client_error(
        &self,
        connection_id: ConnectionId,
        id: RequestId,
        error: JSONRPCErrorError,
    ) {
        let entry = self.take_connection_callback(connection_id, &id).await;

        match entry {
            Some((id, entry)) => {
                // Don't log error messages or data because they may contain credentials.
                warn!(code = error.code, "client responded with error for {id:?}");
                self.analytics_events_client
                    .track_server_request_aborted(now_unix_timestamp_ms(), id.clone());
                if entry.callback.send(Err(error)).is_err() {
                    warn!("could not notify callback for {id:?}: receiver dropped");
                }
            }
            None => {
                warn!("could not find callback for {id:?}");
            }
        }
    }

    pub(crate) async fn cancel_request(&self, id: &RequestId) -> bool {
        let entry = self.take_request_callback(id).await;
        if let Some((request_id, _entry)) = entry {
            self.analytics_events_client
                .track_server_request_aborted(now_unix_timestamp_ms(), request_id);
            true
        } else {
            false
        }
    }

    pub(crate) async fn cancel_all_requests(&self, error: Option<JSONRPCErrorError>) {
        let entries = {
            let mut request_id_to_callback = self.request_id_to_callback.lock().await;
            request_id_to_callback
                .drain()
                .map(|(_, entry)| entry)
                .collect::<Vec<_>>()
        };

        for entry in entries {
            self.analytics_events_client
                .track_server_request_aborted(now_unix_timestamp_ms(), entry.request.id().clone());
            if let Some(error) = error.as_ref()
                && entry.callback.send(Err(error.clone())).is_err()
            {
                let request_id = entry.request.id();
                warn!("could not notify callback for {request_id:?}: receiver dropped");
            }
        }
    }

    async fn take_request_callback(
        &self,
        id: &RequestId,
    ) -> Option<(RequestId, PendingCallbackEntry)> {
        let mut request_id_to_callback = self.request_id_to_callback.lock().await;
        request_id_to_callback.remove_entry(id)
    }

    async fn take_connection_callback(
        &self,
        connection_id: ConnectionId,
        id: &RequestId,
    ) -> Option<(RequestId, PendingCallbackEntry)> {
        let human_approval = self
            .human_approval_connections
            .lock()
            .await
            .contains(&connection_id);
        let mut callbacks = self.request_id_to_callback.lock().await;
        let entry = callbacks.get(id)?;
        if requires_human_approval(&entry.request)
            && (!human_approval || !entry.human_approval_recipients.contains(&connection_id))
        {
            return None;
        }
        if let Some(owner) = entry.verification_owner {
            if owner != connection_id {
                return None;
            }
            if entry.verification_identity != self.verification_identity()
                || entry.verification_auth_revision != self.verification_auth_revision()
            {
                callbacks.remove(id);
                return None;
            }
        }
        callbacks.remove_entry(id)
    }

    pub(crate) async fn pending_requests_for_thread(
        &self,
        thread_id: ThreadId,
    ) -> Vec<ServerRequest> {
        let request_id_to_callback = self.request_id_to_callback.lock().await;
        let mut requests = request_id_to_callback
            .values()
            .filter_map(|entry| {
                (entry.thread_id == Some(thread_id) && entry.verification_owner.is_none())
                    .then_some(entry.request.clone())
            })
            .collect::<Vec<_>>();
        requests.sort_by(|left, right| left.id().cmp(right.id()));
        requests
    }

    pub(crate) async fn cancel_requests_for_thread(
        &self,
        thread_id: ThreadId,
        error: Option<JSONRPCErrorError>,
    ) {
        let entries = {
            let mut request_id_to_callback = self.request_id_to_callback.lock().await;
            let request_ids = request_id_to_callback
                .iter()
                .filter_map(|(request_id, entry)| {
                    (entry.thread_id == Some(thread_id)).then_some(request_id.clone())
                })
                .collect::<Vec<_>>();

            let mut entries = Vec::with_capacity(request_ids.len());
            for request_id in request_ids {
                if let Some(entry) = request_id_to_callback.remove(&request_id) {
                    entries.push(entry);
                }
            }
            entries
        };

        for entry in entries {
            self.analytics_events_client
                .track_server_request_aborted(now_unix_timestamp_ms(), entry.request.id().clone());
            if let Some(error) = error.as_ref()
                && entry.callback.send(Err(error.clone())).is_err()
            {
                let request_id = entry.request.id();
                warn!("could not notify callback for {request_id:?}: receiver dropped");
            }
        }
    }

    pub(crate) async fn send_response<T>(&self, request_id: ConnectionRequestId, response: T)
    where
        T: Into<ClientResponsePayload>,
    {
        self.send_response_as_inner(request_id, response.into(), /*thread_originator*/ None)
            .await;
    }

    pub(crate) async fn send_response_with_thread_originator<T>(
        &self,
        request_id: ConnectionRequestId,
        response: T,
        thread_originator: String,
    ) where
        T: Into<ClientResponsePayload>,
    {
        self.send_response_as_inner(request_id, response.into(), Some(thread_originator))
            .await;
    }

    pub(crate) async fn send_response_as(
        &self,
        request_id: ConnectionRequestId,
        response: ClientResponsePayload,
    ) {
        self.send_response_as_inner(request_id, response, /*thread_originator*/ None)
            .await;
    }

    /// Revalidates a sensitive result after reserving queue capacity, with no
    /// suspension between the identity check and handing off the response.
    pub(crate) async fn send_response_as_checked(
        &self,
        request_id: ConnectionRequestId,
        response: ClientResponsePayload,
        check: impl FnOnce() -> std::result::Result<(), JSONRPCErrorError>,
    ) {
        // Remain cancellable while waiting to deliver a proof, including after native work ends.
        let permit = self.sender.reserve().await;
        let _context = self.take_request_context(&request_id).await;
        let Ok(permit) = permit else {
            return;
        };
        let message = match check() {
            Ok(()) => {
                self.analytics_events_client.track_response(
                    request_id.connection_id.0,
                    request_id.request_id.clone(),
                    &response,
                );
                OutgoingMessage::Response(OutgoingResponse {
                    id: request_id.request_id,
                    result: Box::new(response),
                })
            }
            Err(error) => OutgoingMessage::Error(OutgoingError {
                id: request_id.request_id,
                error,
            }),
        };
        permit.send(OutgoingEnvelope::ToConnection {
            connection_id: request_id.connection_id,
            message,
            write_complete_tx: None,
        });
    }

    async fn send_response_as_inner(
        &self,
        request_id: ConnectionRequestId,
        response: ClientResponsePayload,
        thread_originator: Option<String>,
    ) {
        let connection_id = request_id.connection_id;
        let request_id_for_analytics = request_id.request_id.clone();
        match thread_originator {
            Some(thread_originator) => {
                self.analytics_events_client
                    .track_response_with_thread_originator(
                        connection_id.0,
                        request_id_for_analytics,
                        &response,
                        thread_originator,
                    );
            }
            None => {
                self.analytics_events_client.track_response(
                    connection_id.0,
                    request_id_for_analytics,
                    &response,
                );
            }
        }
        let response = Box::new(response);
        let request_context = self.take_request_context(&request_id).await;
        let outgoing_message = OutgoingMessage::Response(OutgoingResponse {
            id: request_id.request_id,
            result: response,
        });
        self.send_outgoing_message_to_connection(
            request_context,
            connection_id,
            outgoing_message,
            "response",
        )
        .await;
    }

    pub(crate) async fn send_server_notification(&self, notification: ServerNotification) {
        if matches!(
            notification,
            ServerNotification::ThreadArchived(_)
                | ServerNotification::ThreadClosed(_)
                | ServerNotification::ThreadUnarchived(_)
        ) {
            self.analytics_events_client
                .track_notification(&notification);
        }
        self.send_server_notification_to_connections(&[], notification)
            .await;
    }

    /// Queue an optional notification without delaying the request or other connections.
    pub(crate) fn try_send_server_notification(
        &self,
        target: NotificationTarget,
        notification: ServerNotification,
    ) -> bool {
        let permit = match self.sender.try_reserve() {
            Ok(permit) => permit,
            Err(error) => {
                if matches!(target, NotificationTarget::Broadcast) {
                    warn!("failed to queue server notification to clients: {error}");
                }
                return false;
            }
        };
        // Leave room for the authoritative response when progress fills the queue.
        if matches!(target, NotificationTarget::Connection(_)) && self.sender.capacity() == 0 {
            return false;
        }
        let message = timestamped_server_notification(notification);
        permit.send(match target {
            NotificationTarget::Broadcast => OutgoingEnvelope::Broadcast { message },
            NotificationTarget::Connection(connection_id) => OutgoingEnvelope::ToConnection {
                connection_id,
                message,
                write_complete_tx: None,
            },
        });
        true
    }

    pub(crate) async fn send_server_notification_to_connections(
        &self,
        connection_ids: &[ConnectionId],
        notification: ServerNotification,
    ) {
        tracing::trace!(
            targeted_connections = connection_ids.len(),
            "app-server event: {notification}"
        );
        let outgoing_message = timestamped_server_notification(notification);
        if connection_ids.is_empty() {
            if let Err(err) = self
                .sender
                .send(OutgoingEnvelope::Broadcast {
                    message: outgoing_message,
                })
                .await
            {
                warn!("failed to send server notification to client: {err:?}");
            }
            return;
        }
        let messages = std::iter::repeat_n(outgoing_message, connection_ids.len());
        for (connection_id, message) in connection_ids.iter().zip(messages) {
            if let Err(err) = self
                .sender
                .send(OutgoingEnvelope::ToConnection {
                    connection_id: *connection_id,
                    message,
                    write_complete_tx: None,
                })
                .await
            {
                warn!("failed to send server notification to client: {err:?}");
            }
        }
    }

    pub(crate) async fn send_server_notification_to_connection_and_wait(
        &self,
        connection_id: ConnectionId,
        notification: ServerNotification,
    ) -> bool {
        tracing::trace!("app-server event: {notification}");
        let outgoing_message = timestamped_server_notification(notification);
        let (write_complete_tx, write_complete_rx) = oneshot::channel();
        if let Err(err) = self
            .sender
            .send(OutgoingEnvelope::ToConnection {
                connection_id,
                message: outgoing_message,
                write_complete_tx: Some(write_complete_tx),
            })
            .await
        {
            warn!("failed to send server notification to client: {err:?}");
        }
        write_complete_rx.await.is_ok()
    }

    pub(crate) async fn send_error(
        &self,
        request_id: ConnectionRequestId,
        error: impl Into<JSONRPCErrorError>,
    ) {
        let request_context = self.take_request_context(&request_id).await;
        self.send_error_inner(request_context, request_id, error.into())
            .await;
    }

    pub(crate) async fn send_result<T, E>(
        &self,
        request_id: ConnectionRequestId,
        result: std::result::Result<T, E>,
    ) where
        T: Into<ClientResponsePayload>,
        E: Into<JSONRPCErrorError>,
    {
        match result {
            Ok(response) => {
                self.send_response(request_id, response).await;
            }
            Err(error) => self.send_error(request_id, error).await,
        }
    }

    async fn send_error_inner(
        &self,
        request_context: Option<RequestContext>,
        request_id: ConnectionRequestId,
        error: JSONRPCErrorError,
    ) {
        let outgoing_message = OutgoingMessage::Error(OutgoingError {
            id: request_id.request_id,
            error,
        });
        self.send_outgoing_message_to_connection(
            request_context,
            request_id.connection_id,
            outgoing_message,
            "error",
        )
        .await;
    }

    async fn send_outgoing_message_to_connection(
        &self,
        request_context: Option<RequestContext>,
        connection_id: ConnectionId,
        message: OutgoingMessage,
        message_kind: &'static str,
    ) {
        // Process requests serialize by handle. A blocked resize reply would also block the next kill.
        let sender = if request_context
            .as_ref()
            .is_some_and(|ctx| ctx.is_process_request)
        {
            &self.process_reply_sender
        } else {
            &self.sender
        };
        // The spawn reply must reach the embedder before the collectors can publish output.
        let (written_tx, written_rx) = (!sender.same_channel(&self.sender))
            .then(oneshot::channel)
            .unzip();
        let send_fut = sender.send(OutgoingEnvelope::ToConnection {
            connection_id,
            message,
            write_complete_tx: written_tx,
        });
        let send_result = if let Some(request_context) = request_context {
            send_fut.instrument(request_context.span()).await
        } else {
            send_fut.await
        };

        if let Err(err) = send_result {
            warn!("failed to send {message_kind} to client: {err:?}");
        } else if let Some(written_rx) = written_rx {
            let _ = written_rx.await;
        }
    }
}

fn now_unix_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or_default()
}

fn timestamped_server_notification(notification: ServerNotification) -> OutgoingMessage {
    OutgoingMessage::AppServerNotification(ServerNotificationEnvelope {
        notification,
        emitted_at_ms: Some(now_unix_timestamp_ms().try_into().unwrap_or_default()),
    })
}

fn requires_human_approval(request: &ServerRequest) -> bool {
    matches!(request, ServerRequest::CommandExecutionRequestApproval { params, .. }
        if params.kind == codex_app_server_protocol::CommandExecutionApprovalKind::HumanCommand)
}
