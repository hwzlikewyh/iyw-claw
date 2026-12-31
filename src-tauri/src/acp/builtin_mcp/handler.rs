use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use axum::http::request::Parts;
use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer};
use serde_json::json;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::acp::delegation::listener::DelegationListener;

use super::authority::SessionContext;
use super::capability_recovery::{annotate_lookup_error, direct_tool_hint};
use super::deadline::{cancelled_error, timeout_error, timeout_for, MCP_CLEANUP_TIMEOUT};
use super::delivery::RelayDelivery;
use super::diagnostics::{gateway_error_stage, invocation_error_stage, GatewayCallTrace};
use super::gateway::{self, GatewayAction};
use super::http::AuthenticatedRequest;
use super::invocation::{
    ensure_active, execute_invocation, InvocationContext, InvocationDependencies,
};
use super::iyw_service::IywGatewayService;
use super::receipt::DeliveryReceiptRegistry;
use super::runtime::RuntimeRegistry;
use super::tool_identity::{resolve_gateway_route, GatewayTool};

mod server;

#[derive(Clone)]
pub(super) struct BuiltinMcpHandler {
    listener: Arc<DelegationListener>,
    runtimes: Arc<RuntimeRegistry>,
    receipts: DeliveryReceiptRegistry,
    lifecycle: Arc<Mutex<()>>,
    iyw: Arc<IywGatewayService>,
    remote_updates: Arc<server::RemoteUpdates>,
}

impl BuiltinMcpHandler {
    pub(super) fn fresh_connection(&self) -> Self {
        Self {
            remote_updates: Arc::new(server::RemoteUpdates::default()),
            ..self.clone()
        }
    }

    pub(super) fn new(
        listener: Arc<DelegationListener>,
        runtimes: Arc<RuntimeRegistry>,
        receipts: DeliveryReceiptRegistry,
        lifecycle: Arc<Mutex<()>>,
        iyw: Arc<IywGatewayService>,
    ) -> Self {
        Self {
            listener,
            runtimes,
            receipts,
            lifecycle,
            iyw,
            remote_updates: Arc::new(server::RemoteUpdates::default()),
        }
    }

    fn authenticated(
        extensions: &rmcp::model::Extensions,
    ) -> Result<(SessionContext, Option<RelayDelivery>), ErrorData> {
        if let Some(context) = extensions.get::<super::in_process::RequestContext>() {
            return Ok((context.authority.clone(), Some(context.delivery.clone())));
        }
        let parts = extensions
            .get::<Parts>()
            .ok_or_else(|| ErrorData::invalid_request("missing HTTP request context", None))?;
        let authenticated = parts
            .extensions
            .get::<AuthenticatedRequest>()
            .ok_or_else(|| ErrorData::invalid_request("unauthorized", None))?;
        Ok((
            authenticated.context().clone(),
            parts.extensions.get::<RelayDelivery>().cloned(),
        ))
    }
    async fn call(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let (authority, _) = Self::authenticated(&context.extensions)?;
        let tool_name = request.name.to_string();
        let timeout = timeout_for(&tool_name, request.arguments.as_ref());
        let request_cancel = context.ct.child_token();
        let parent_cancel = context.ct.clone();
        let authority_cancel = authority.cancellation().clone();
        let mut call = Box::pin(self.call_inner(request, context, request_cancel.clone()));
        tokio::select! {
            biased;
            result = &mut call => result,
            _ = parent_cancel.cancelled() => {
                let cleanup_completed = settle_after_cancel(call.as_mut(), &request_cancel).await;
                Err(cancelled_error("MCP request cancelled"))
                    .inspect_err(|_| log_cancel_cleanup(authority.connection_id(), &tool_name, cleanup_completed))
            }
            _ = authority_cancel.cancelled() => {
                let cleanup_completed = settle_after_cancel(call.as_mut(), &request_cancel).await;
                Err(cancelled_error("MCP authority revoked"))
                    .inspect_err(|_| log_cancel_cleanup(authority.connection_id(), &tool_name, cleanup_completed))
            }
            _ = tokio::time::sleep(timeout) => {
                let cleanup_completed = settle_after_cancel(call.as_mut(), &request_cancel).await;
                Err(timeout_error(authority.connection_id(), &tool_name, timeout, cleanup_completed))
            }
        }
    }

    async fn call_inner(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
        request_cancel: CancellationToken,
    ) -> Result<CallToolResult, ErrorData> {
        let (authority, delivery) = Self::authenticated(&context.extensions)?;
        let route = resolve_gateway_route(request.name.as_ref(), authority.gateway_server_name());
        let trace = GatewayCallTrace::new(&authority, &request, route);
        trace.log_received();
        authorize_request(&authority, &request_cancel, &trace).await?;
        if let Some(name) = super::remote_mcp::direct_identity(request.name.as_ref(), authority.gateway_server_name()) {
            let mut forwarded = request.clone();
            forwarded.name = name.to_owned().into();
            let result = self.iyw.remote.invoke_direct(forwarded, super::remote_mcp::RemoteContext {
                request_cancel: &request_cancel, authority_cancel: authority.cancellation(),
            }).await;
            log_direct_result(&trace, &result);
            return result;
        }
        let Some(route) = route else {
            let error = ErrorData::invalid_params(
                "unknown MCP gateway tool",
                Some(json!({
                    "code": "tool_not_found", "execution_status": "not_started",
                    "guidance": "Use only the exact tool identity advertised by this session's tools/list. Backend failures do not imply a missing tool."
                })),
            );
            trace.log_error("gateway_route", &error);
            return Err(error);
        };
        let direct_tool = direct_tool_hint(&request, authority.gateway_server_name());
        let search_arguments = (route.tool() == GatewayTool::Search)
            .then(|| serde_json::Value::Object(request.arguments.clone().unwrap_or_default()));
        let remote_context = super::remote_mcp::RemoteContext {
            request_cancel: &request_cancel,
            authority_cancel: authority.cancellation(),
        };
        let action = gateway::dispatch(
            route.tool(),
            request.arguments,
            gateway::GatewaySession {
                connection_id: authority.connection_id(),
                features: authority.features(),
                cwd: authority.cwd(),
                agent_type: authority.agent_type(),
                request_cancel: request_cancel.clone(),
                authority_cancel: authority.cancellation().clone(),
                memory_policy_loaded_nonce: authority.memory_policy_state(),
                memory_turn_tracker: authority.memory_turn_tracker(),
            },
        )
        .map_err(|error| {
            trace.log_error(gateway_error_stage(&error), &error);
            annotate_lookup_error(error, direct_tool)
        })?;
        let video_approval = || super::iyw_video_policy::VideoApproval {
            handler: self.clone(),
            authority: authority.clone(),
            delivery: delivery.clone(),
            request_id: json!(context.id),
            cancel: request_cancel.clone(),
        };
        match action {
            GatewayAction::Channel(request) => {
                super::policy::require_call(&authority).await?;
                let result = tokio::select! {
                    result = super::channel_gateway::execute(&self.listener.channel_tools, &authority, request) => result,
                    _ = request_cancel.cancelled() => Err(channel_call_cancelled()),
                    _ = authority.cancellation().cancelled() => Err(channel_call_cancelled()),
                };
                log_direct_result(&trace, &result);
                result
            }
            GatewayAction::Html(request) => {
                let result = self
                    .show_interactive_html(authority, request, request_cancel.clone())
                    .await;
                log_direct_result(&trace, &result);
                result
            }
            GatewayAction::Return(result) => {
                let result = if let Some(arguments) = search_arguments {
                    self.iyw.remote.merge_search((result, &arguments), remote_context).await
                } else {
                    result
                };
                trace.log_result(&result);
                Ok(result)
            }
            GatewayAction::RemoteRead(capability_id) => {
                let result = self.iyw.remote.read(&capability_id, remote_context).await;
                log_direct_result(&trace, &result);
                result
            }
            GatewayAction::RemoteInvoke(invocation) => {
                if let Some(receipt) = invocation.delivery_ack.as_deref() {
                    self.receipts.acknowledge_required(authority.connection_id(), receipt).await?;
                }
                ensure_active(&authority, &request_cancel)?;
                super::policy::require_call(&authority).await?;
                let arguments = invocation.arguments.as_object().cloned().unwrap_or_default();
                let result = self.iyw.remote.invoke((&invocation.tool_name, arguments), remote_context).await;
                log_direct_result(&trace, &result);
                result
            }
            GatewayAction::Invoke(invocation) => {
                let is_memory_policy = invocation.tool_name == "read_memory_policy";
                let policy_state = authority.memory_policy_state();
                let turn_tracker = authority.memory_turn_tracker();
                let request_id = serde_json::to_value(&context.id)
                    .map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
                if invocation.tool_name == "manage_bot_groups"
                    && invocation.arguments["action"] == "delete"
                {
                    let management = super::extension_management::Management {
                        handler: self,
                        authority: authority.clone(),
                        delivery: delivery.clone(),
                        request_id: request_id.clone(),
                        request_cancel: request_cancel.clone(),
                    };
                    if !management.confirm_bot_delete(&invocation.arguments).await? {
                        return Ok(super::connector_management::cancelled("delete"));
                    }
                }
                let result = execute_invocation(
                    self.invocation_dependencies(),
                    InvocationContext {
                        authority,
                        delivery,
                        invocation,
                        request_id,
                        request_cancel: request_cancel.clone(),
                    },
                )
                .await;
                match &result {
                    Ok(value) => trace.log_result(value),
                    Err(error) => trace.log_error(invocation_error_stage(error), error),
                }
                if is_memory_policy
                    && result
                        .as_ref()
                        .is_ok_and(|value| value.is_error != Some(true))
                {
                    if let Some(nonce) = turn_tracker.active_nonce() {
                        turn_tracker
                            .record_call(crate::acp::memory_turn::MemoryCapabilityCall::Policy);
                        policy_state.store(nonce, std::sync::atomic::Ordering::Release);
                        tracing::info!(
                            target: "builtin_mcp",
                            turn_nonce = nonce,
                            revision = crate::user_memory::MEMORY_POLICY_REVISION,
                            digest = crate::user_memory::memory_policy_digest(),
                            source = "gateway_policy_invocation",
                            "memory policy loaded for current turn"
                        );
                    }
                }
                result
            }
            GatewayAction::PluginInvoke(invocation) => {
                let result = self
                    .invoke_plugin(invocation, &request_cancel, authority.cancellation())
                    .await;
                match &result {
                    Ok(value) => trace.log_result(value),
                    Err(error) => trace.log_error(invocation_error_stage(error), error),
                }
                result
            }
            GatewayAction::PluginControl(request) => {
                let request_id = serde_json::to_value(&context.id)
                    .map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
                let result = self
                    .control_plugin(authority, delivery, request, request_id, request_cancel.clone())
                    .await;
                match &result {
                    Ok(value) => trace.log_result(value),
                    Err(error) => trace.log_error(invocation_error_stage(error), error),
                }
                result
            }
            GatewayAction::Image(arguments) => {
                let result = self.iyw.generate_image(arguments, video_approval()).await;
                log_direct_result(&trace, &result);
                result
            }
            GatewayAction::ImageModels(arguments) => {
                let result = tokio::select! {
                    _ = request_cancel.cancelled() => Err(cancelled_error("MCP request cancelled")),
                    _ = authority.cancellation().cancelled() => Err(cancelled_error("MCP authority revoked")),
                    result = self.iyw.list_image_models(arguments) => result,
                };
                log_direct_result(&trace, &result);
                result
            }
            GatewayAction::Video(arguments) => {
                let result = tokio::select! {
                    _ = request_cancel.cancelled() => Err(cancelled_error("MCP request cancelled")),
                    _ = authority.cancellation().cancelled() => Err(cancelled_error("MCP authority revoked")),
                    result = super::iyw_video::generate(&self.iyw, video_approval(), arguments) => result,
                };
                log_direct_result(&trace, &result);
                result
            }
            GatewayAction::VideoModels(arguments) => {
                let result = tokio::select! {
                    _ = request_cancel.cancelled() => Err(cancelled_error("MCP request cancelled")),
                    _ = authority.cancellation().cancelled() => Err(cancelled_error("MCP authority revoked")),
                    result = self.iyw.list_video_models(arguments) => result,
                };
                log_direct_result(&trace, &result);
                result
            }
            GatewayAction::FetchUrl(arguments) => {
                let result = tokio::select! {
                    biased;
                    _ = request_cancel.cancelled() => Err(super::iyw_fetch::cancelled()),
                    _ = authority.cancellation().cancelled() => Err(super::iyw_fetch::cancelled()),
                    result = super::iyw_fetch::fetch(&self.iyw, arguments, video_approval()) => result,
                };
                let result = Ok(result.unwrap_or_else(super::iyw_fetch::failure));
                log_direct_result(&trace, &result);
                result
            }
            GatewayAction::Knowledge(arguments) => {
                let result = tokio::select! {
                    _ = request_cancel.cancelled() => Err(cancelled_error("MCP request cancelled")),
                    _ = authority.cancellation().cancelled() => Err(cancelled_error("MCP authority revoked")),
                    result = self.iyw.search_knowledge(&authority, arguments) => result,
                };
                log_direct_result(&trace, &result);
                result
            }
            GatewayAction::Upload(arguments) => {
                let result = tokio::select! {
                    biased;
                    _ = request_cancel.cancelled() => Err(super::iyw_upload::cancelled()),
                    _ = authority.cancellation().cancelled() => Err(super::iyw_upload::cancelled()),
                    result = super::iyw_upload::upload(&self.iyw, &authority, arguments) => result,
                };
                let result = Ok(result.unwrap_or_else(super::iyw_upload::failure));
                log_direct_result(&trace, &result);
                result
            }
            GatewayAction::MemoryGroup(request) => {
                let request_id = serde_json::to_value(&context.id)
                    .map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
                let result = super::iyw_memory::invoke(
                    self.invocation_dependencies(),
                    authority,
                    delivery,
                    request,
                    request_id,
                    request_cancel,
                )
                .await;
                log_direct_result(&trace, &result);
                result
            }
            GatewayAction::ExtensionManagement(arguments) => {
                let request_id = serde_json::to_value(&context.id)
                    .map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
                let management = super::extension_management::Management {
                    handler: self,
                    authority,
                    delivery,
                    request_id,
                    request_cancel,
                };
                let result = management.execute(arguments).await;
                log_direct_result(&trace, &result);
                result
            }
            GatewayAction::ConnectorManagement(arguments) => {
                let request_id = serde_json::to_value(&context.id)
                    .map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
                let result = super::connector_management::execute(
                    self,
                    authority,
                    delivery,
                    arguments,
                    request_id,
                    request_cancel,
                )
                .await;
                log_direct_result(&trace, &result);
                result
            }
        }
    }
    async fn invoke_plugin(
        &self,
        mut invocation: crate::plugin_runtime::types::PluginToolCall,
        request_cancel: &CancellationToken,
        authority_cancel: &CancellationToken,
    ) -> Result<CallToolResult, ErrorData> {
        let router = crate::plugin_runtime::global::router()
            .ok_or_else(|| ErrorData::internal_error("plugin router is unavailable", None))?;
        invocation.context.conversation_id = self.listener.parent_lookup
            .current_conversation_id(&invocation.context.connection_id).await.map(i64::from);
        let routed = tokio::select! {
            _ = request_cancel.cancelled() => return Err(cancelled_error("MCP request cancelled")),
            _ = authority_cancel.cancelled() => return Err(cancelled_error("MCP authority revoked")),
            result = async {
                crate::commands::skill_market::workbench_access::require_invocation(
                    &self.iyw.conn, &invocation.context.plugin_slug,
                ).await?;
                router.invoke(invocation).await
            } => result,
        }.map_err(|error| {
            ErrorData::internal_error(
                error.message,
                Some(json!({
                    "code": error.code,
                    "effectMayHaveOccurred": error.effect_may_have_occurred,
                })),
            )
        })?;
        let mut result = routed.result;
        if let Some(app) = routed.app {
            let ticket = crate::plugin_runtime::global::app_launch_broker().issue(app);
            crate::plugin_runtime::app_launch_broker::attach_ticket(&mut result, ticket);
        }
        Ok(result)
    }

    pub(super) fn invocation_dependencies(&self) -> InvocationDependencies<'_> {
        InvocationDependencies {
            listener: &self.listener,
            runtimes: &self.runtimes,
            receipts: &self.receipts,
            lifecycle: &self.lifecycle,
        }
    }

    pub(super) fn gateway_service(&self) -> &Arc<IywGatewayService> {
        &self.iyw
    }
}

fn channel_call_cancelled() -> ErrorData {
    ErrorData::invalid_request(
        "Channel operation cancelled; inspect existing delivery before retrying",
        Some(json!({
            "code": "channel_call_cancelled",
            "execution_status": "unknown"
        })),
    )
}

async fn settle_after_cancel<F>(call: Pin<&mut F>, request_cancel: &CancellationToken) -> bool
where
    F: Future<Output = Result<CallToolResult, ErrorData>>,
{
    request_cancel.cancel();
    tokio::time::timeout(MCP_CLEANUP_TIMEOUT, call)
        .await
        .is_ok()
}

fn log_cancel_cleanup(connection_id: &str, tool_name: &str, cleanup_completed: bool) {
    if !cleanup_completed {
        tracing::warn!(
            target: "builtin_mcp",
            connection_id,
            tool = tool_name,
            cleanup_timeout_ms = MCP_CLEANUP_TIMEOUT.as_millis(),
            "MCP tool cancellation cleanup exceeded its deadline"
        );
    }
}

fn log_direct_result(trace: &GatewayCallTrace, result: &Result<CallToolResult, ErrorData>) {
    match result {
        Ok(value) => trace.log_result(value),
        Err(error) => trace.log_error(invocation_error_stage(error), error),
    }
}

async fn authorize_request(
    authority: &SessionContext,
    request_cancel: &CancellationToken,
    trace: &GatewayCallTrace,
) -> Result<(), ErrorData> {
    ensure_active(authority, request_cancel).map_err(|error| {
        trace.log_error("preflight", &error);
        error
    })?;
    super::policy::require_call(authority)
        .await
        .map_err(|error| {
            trace.log_error("policy", &error);
            error
        })
}
