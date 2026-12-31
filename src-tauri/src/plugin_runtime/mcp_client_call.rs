use super::PluginMcpClient;
use crate::plugin_runtime::types::PluginInvokeError;
use rmcp::model::{CallToolRequestParams, CallToolResult};

impl PluginMcpClient {
    pub async fn call_tool(
        &self,
        name: String,
        arguments: serde_json::Map<String, serde_json::Value>,
    ) -> Result<CallToolResult, PluginInvokeError> {
        self.call_tool_scoped(name, arguments, (None, None)).await
    }

    pub async fn call_tool_scoped(
        &self,
        name: String,
        arguments: serde_json::Map<String, serde_json::Value>,
        (conversation_id, draft_id): (Option<i64>, Option<i32>),
    ) -> Result<CallToolResult, PluginInvokeError> {
        let mut request = CallToolRequestParams::new(name).with_arguments(arguments);
        let mut meta = rmcp::model::Meta::new();
        if let Some(id) = draft_id.filter(|id| *id < 0) {
            meta.insert("iyw/draftId".into(), serde_json::json!(id.to_string()));
        }
        if let Some(id) = conversation_id.filter(|id| *id > 0) {
            meta.insert(
                "iyw/conversationId".into(),
                serde_json::json!(id.to_string()),
            );
        }
        if !meta.is_empty() {
            request.meta = Some(meta);
        }
        self.peer.call_tool(request).await.map_err(|error| {
            PluginInvokeError::after_dispatch("plugin_call_failed", error.to_string())
        })
    }
}
