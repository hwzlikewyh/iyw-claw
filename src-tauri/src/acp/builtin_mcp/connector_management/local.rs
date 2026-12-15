use super::super::extension_management::Management;
use super::{active_conversation_id, cancelled, success, Request};
use crate::commands::{mcp, mcp_check, mcp_conversation, mcp_conversation_applied};
use rmcp::{model::CallToolResult, ErrorData};
use serde_json::{json, Value};
use std::{io::Read, path::Path};

const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
const MAX_SERVER_ID: usize = 128;

pub(super) async fn execute(
    ctx: &Management<'_>,
    request: Request,
) -> Result<CallToolResult, ErrorData> {
    match request {
        Request::ConversationStatus => status(ctx).await,
        Request::ImportLocal {
            server_id,
            config_path,
        } => import(ctx, server_id, config_path).await,
        Request::Check { server_id } => check(ctx, server_id).await,
        _ => Err(invalid("连接器操作无效")),
    }
}

async fn status(ctx: &Management<'_>) -> Result<CallToolResult, ErrorData> {
    let id = active_conversation_id(ctx.handler, &ctx.authority).await?;
    let current = mcp_conversation::read(&ctx.handler.gateway_service().conn, id)
        .await
        .map_err(safe_error)?;
    let projected = mcp_conversation_applied::applied_revision(id);
    let connectors: Vec<_> = current
        .connectors
        .iter()
        .map(|item| {
            json!({
                "id":item.id,"name":item.name,"protocol":item.protocol,
                "compatible":item.compatible,"requires_migration":item.requires_migration,
                "selected":current.selected.contains(&item.id),"reason":item.reason
            })
        })
        .collect();
    Ok(success(
        "conversation_status",
        json!({
            "connectors":connectors,"revision":current.revision,"projected_revision":projected,
            "reconnect_required":projected.map(|revision|revision!=current.revision)
        }),
    ))
}

async fn check(ctx: &Management<'_>, id: String) -> Result<CallToolResult, ErrorData> {
    let db = &ctx.handler.gateway_service().conn;
    let spec = mcp_check::snapshot(db, &id).await.map_err(safe_error)?;
    if spec.get("iyw_builtin").is_some() || id == "iyw-capability-gateway" {
        return Err(invalid("内置网关不能作为外部连接器检查"));
    }
    let prompt =
        format!("检查连接器 {id}？这可能启动该连接器的本机进程或连接远程服务，并读取工具列表。");
    if !ctx.confirm(prompt, "检查连接").await? {
        return Ok(cancelled("check"));
    }
    let result = mcp_check::check_expected(db, &id, Some(&spec))
        .await
        .map_err(safe_error)?;
    Ok(success(
        "check",
        json!({"id":id,"state":result.state,"tool_count":result.tool_count}),
    ))
}

async fn import(
    ctx: &Management<'_>,
    id: String,
    path: String,
) -> Result<CallToolResult, ErrorData> {
    validate_source(&id, &path)?;
    let source = (path.clone(), id.clone());
    let spec = tokio::task::spawn_blocking(move || read_config(Path::new(&source.0), &source.1))
        .await
        .map_err(|_| invalid("配置文件读取中断"))??;
    let endpoint = endpoint_label(&spec)?;
    let prompt = format!(
        "将 {path} 中的连接器 {id} 导入原助理？来源为 {endpoint}。仅保存这一项，默认全局关闭。启用或检查时可能执行配置指定的本机命令或连接远程地址。请确保配置和参数可信。"
    );
    if !ctx.confirm(prompt, "导入连接器").await? {
        return Ok(cancelled("import_local"));
    }
    let stored = mcp::import_new_server(&ctx.handler.gateway_service().conn, &id, spec)
        .await
        .map_err(safe_error)?;
    tracing::info!(connector=%id,enabled=stored.enabled,"[MCP] 已从本机配置导入连接器");
    Ok(success(
        "import_local",
        json!({"id":stored.id,"protocol":stored.spec["type"],
        "app_managed_global_enabled":stored.enabled,"requires_conversation_selection":true}),
    ))
}

fn validate_source(id: &str, source: &str) -> Result<(), ErrorData> {
    if id.is_empty()
        || id.len() > MAX_SERVER_ID
        || id.starts_with('.')
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
        || id.to_ascii_lowercase().starts_with("iyw-")
    {
        return Err(invalid("请选择有效的非内置连接器 ID"));
    }
    let path = Path::new(source);
    if !path.is_absolute()
        || source.starts_with(r"\\")
        || source.starts_with("//")
        || source.chars().any(char::is_control)
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        return Err(invalid("请提供宿主本机 JSON 文件的绝对路径"));
    }
    Ok(())
}

fn read_config(path: &Path, id: &str) -> Result<Value, ErrorData> {
    let failed = || invalid("无法读取本机 MCP JSON 配置，请检查路径、格式和大小");
    let info = std::fs::symlink_metadata(path).map_err(|_| failed())?;
    if !info.is_file() || info.len() > MAX_CONFIG_BYTES {
        return Err(failed());
    }
    let file = std::fs::File::open(path).map_err(|_| failed())?;
    let mut data = Vec::new();
    file.take(MAX_CONFIG_BYTES + 1)
        .read_to_end(&mut data)
        .map_err(|_| failed())?;
    if data.len() as u64 > MAX_CONFIG_BYTES {
        return Err(failed());
    }
    let root: Value = serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data))
        .map_err(|_| failed())?;
    let entry = root
        .get("mcpServers")
        .and_then(|items| items.get(id))
        .and_then(Value::as_object)
        .ok_or_else(|| invalid("配置中没有匹配的 mcpServers 条目"))?;
    validate_fields(entry)?;
    mcp::canonicalize_plugin_spec(&Value::Object(entry.clone()))
        .map_err(|_| invalid("连接器配置不符合宿主支持的格式"))
}

fn validate_fields(entry: &serde_json::Map<String, Value>) -> Result<(), ErrorData> {
    for (key, value) in entry {
        let valid = match key.as_str() {
            "type" | "url" | "command" | "cwd" => value
                .as_str()
                .is_some_and(|s| !s.chars().any(char::is_control)),
            "args" => value
                .as_array()
                .is_some_and(|args| args.iter().all(Value::is_string)),
            "startup_timeout_sec" | "tool_timeout_sec" | "timeout" | "startupTimeout" => {
                value.is_u64()
            }
            "env" | "headers" => value.as_object().is_some_and(|o| o.is_empty()),
            _ => false,
        };
        if !valid {
            return Err(invalid("配置含敏感或不支持的字段，请在连接器设置中配置"));
        }
    }
    if entry.contains_key("url") == entry.contains_key("command") {
        return Err(invalid("连接器应只指定一种传输方式"));
    }
    Ok(())
}

fn endpoint_label(spec: &Value) -> Result<String, ErrorData> {
    if let Some(command) = spec["command"].as_str() {
        return Ok(format!("本机程序 {command}"));
    }
    let url = spec["url"]
        .as_str()
        .and_then(|raw| reqwest::Url::parse(raw).ok())
        .filter(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
        })
        .ok_or_else(|| invalid("远程连接器只允许无凭据、无查询参数的 HTTP(S) 地址"))?;
    Ok(url.origin().ascii_serialization())
}

fn safe_error(error: crate::app_error::AppCommandError) -> ErrorData {
    ErrorData::internal_error(error.message, None)
}

fn invalid(message: &'static str) -> ErrorData {
    ErrorData::invalid_params(message, None)
}
