use super::{PluginAppRegistry, PluginInvokeError};
use serde_json::Value;

const MAX_ERROR_PREFIX: usize = 512;
const IO_ERRORS: [&str; 7] = [
    "EISDIR", "ENOENT", "ENOTDIR", "EPERM", "EACCES", "ENOSPC", "EROFS",
];

// 只检查错误前缀中的系统错误码。原始报错可能包含用户目录、文件名或输入内容。
fn io_kind(message: &str) -> &'static str {
    let prefix = &message.as_bytes()[..message.len().min(MAX_ERROR_PREFIX)];
    IO_ERRORS
        .into_iter()
        .find(|code| {
            prefix
                .windows(code.len())
                .any(|part| part == code.as_bytes())
        })
        .unwrap_or("unknown")
}

fn failure(
    reply: &Result<Option<Value>, PluginInvokeError>,
) -> Option<(&'static str, &'static str, bool)> {
    match reply {
        Err(error) => Some((
            error.code,
            io_kind(&error.message),
            error.effect_may_have_occurred,
        )),
        Ok(Some(value)) if value["isError"] == true => {
            let message = value.pointer("/content/0/text").and_then(Value::as_str);
            Some(("tool_error", io_kind(message.unwrap_or_default()), true))
        }
        _ => None,
    }
}

impl PluginAppRegistry {
    // 只在握手完成或者首次遇到某类错误时记录，延迟回执不得归到同一实例的新租约。
    pub(crate) fn observe_reply(
        &self,
        (id, nonce): (&str, &str),
        method: &str,
        reply: &Result<Option<Value>, PluginInvokeError>,
    ) {
        let error = failure(reply);
        if error.is_none() && method != "ui/notifications/initialized" {
            return;
        }
        let key = match (method, error) {
            (_, None) => "initialized",
            ("tools/call", Some(("tool_error", _, _))) => "tool_result",
            ("tools/call", _) => "tool_request",
            ("resources/read" | "resources/list", _) => "resource",
            _ => "host",
        };
        let mut leases = self.leases.write().unwrap_or_else(|p| p.into_inner());
        let Some(lease) = leases.get_mut(id) else {
            return;
        };
        if lease.nonce != nonce || !lease.reported.insert(key) {
            return;
        }
        let launch = &lease.launch;
        let plugin = launch.plugin_slug.clone();
        let version = launch.plugin_version.clone();
        let app = launch.app_key.clone();
        drop(leases);
        if let Some((code, io, effect_possible)) = error {
            tracing::warn!(%plugin, %version, %app, method, code, io, effect_possible, "Plugin app request failed");
        } else {
            tracing::info!(%plugin, %version, %app, "Plugin app handshake completed");
        }
    }
}
