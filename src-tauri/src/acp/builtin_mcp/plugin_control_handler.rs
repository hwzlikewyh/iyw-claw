use rmcp::model::CallToolResult;
use rmcp::ErrorData;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::authority::SessionContext;
use super::capability::ResolvedCapability;
use super::delivery::RelayDelivery;
use super::handler::BuiltinMcpHandler;
use super::invocation::{ensure_active, execute_invocation, InvocationContext};
use super::plugin_control::{PluginControlRequest, PluginEnableRequest, PluginInstallRequest};
use super::plugin_control_support::{
    approve_scope, approved, control_result, installed_plugin, load_install_candidate,
    permission_summary, plugin_database,
};

struct PluginApproval {
    authority: SessionContext,
    delivery: Option<RelayDelivery>,
    request_id: Value,
    request_cancel: CancellationToken,
    question_id: &'static str,
    header: &'static str,
    question: String,
    approve_label: &'static str,
}

impl BuiltinMcpHandler {
    pub(super) async fn control_plugin(
        &self,
        authority: SessionContext,
        delivery: Option<RelayDelivery>,
        request: PluginControlRequest,
        request_id: Value,
        request_cancel: CancellationToken,
    ) -> Result<CallToolResult, ErrorData> {
        match request {
            PluginControlRequest::Install(request) => {
                self.install_plugin(authority, delivery, request, request_id, request_cancel)
                    .await
            }
            PluginControlRequest::Enable(request) => {
                self.enable_plugin(authority, delivery, request, request_id, request_cancel)
                    .await
            }
        }
    }

    async fn install_plugin(
        &self,
        authority: SessionContext,
        delivery: Option<RelayDelivery>,
        request: PluginInstallRequest,
        request_id: Value,
        request_cancel: CancellationToken,
    ) -> Result<CallToolResult, ErrorData> {
        ensure_active(&authority, &request_cancel)?;
        let database = plugin_database()?;
        let candidate = load_install_candidate(&database, &request).await?;
        if installed_plugin(&candidate.name).is_some() {
            return Err(ErrorData::invalid_params(
                "plugin is already installed; enable the installed plugin instead",
                Some(json!({"code": "plugin_already_installed"})),
            ));
        }
        let prompt = format!(
            "Install official plugin {} version {}? This downloads executable plugin code. Permissions: {}",
            candidate.name,
            candidate.version,
            permission_summary(&candidate.permissions)
        );
        let answer = self
            .ask_plugin_approval(PluginApproval {
                authority: authority.clone(),
                delivery,
                request_id,
                request_cancel: request_cancel.clone(),
                question_id: "plugin-install-approval",
                header: "Install",
                question: prompt,
                approve_label: "Install",
            })
            .await?;
        if !approved(&answer, "Install") {
            return Ok(super::connector_management::cancelled("install_plugin"));
        }
        ensure_active(&authority, &request_cancel)?;
        super::policy::require_call(&authority).await?;
        crate::commands::skill_market::install_core(
            &database,
            request.skill_id.clone(),
            candidate.version.clone(),
            vec![authority.agent_type()],
        )
        .await
        .map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
        let verified = installed_plugin(&candidate.name).is_some_and(|plugin| {
            plugin.market_skill_id.to_string() == request.skill_id
                && plugin.version == candidate.version
        });
        if !verified {
            return Ok(CallToolResult::structured_error(json!({
                "success":false,"code":"plugin_install_unverified","action":"install_plugin",
                "market_id":request.skill_id,"plugin_slug":candidate.name,
                "version":candidate.version,"effectMayHaveOccurred":true
            })));
        }
        let mut result = control_result("installed");
        if let Some(view) = result.structured_content.as_mut() {
            view["market_id"] = json!(request.skill_id);
            view["plugin_slug"] = json!(candidate.name);
            view["version"] = json!(candidate.version);
        }
        Ok(result)
    }

    async fn enable_plugin(
        &self,
        authority: SessionContext,
        _delivery: Option<RelayDelivery>,
        request: PluginEnableRequest,
        _request_id: Value,
        request_cancel: CancellationToken,
    ) -> Result<CallToolResult, ErrorData> {
        ensure_active(&authority, &request_cancel)?;
        let plugin = installed_plugin(&request.plugin_slug).ok_or_else(|| {
            ErrorData::invalid_params(
                "installed plugin is unavailable",
                Some(json!({"code": "plugin_unavailable"})),
            )
        })?;
        ensure_active(&authority, &request_cancel)?;
        let database = plugin_database()?;
        approve_scope(&database, &plugin, &authority).await?;
        Ok(control_result("enabled"))
    }

    async fn ask_plugin_approval(
        &self,
        approval: PluginApproval,
    ) -> Result<CallToolResult, ErrorData> {
        let ask = ResolvedCapability {
            tool_name: "ask_user_question".to_string(),
            arguments: json!({"questions": [{
                "id": approval.question_id,
                "header": approval.header,
                "question": approval.question,
                "options": [
                    {"label": approval.approve_label, "description": "Apply only to this workspace and Agent."},
                    {"label": "Cancel", "description": "Keep the plugin disabled."}
                ]
            }]}),
            delivery_ack: None,
        };
        execute_invocation(
            self.invocation_dependencies(),
            InvocationContext {
                authority: approval.authority,
                delivery: approval.delivery,
                invocation: ask,
                request_id: approval.request_id,
                request_cancel: approval.request_cancel,
            },
        )
        .await
    }
}
