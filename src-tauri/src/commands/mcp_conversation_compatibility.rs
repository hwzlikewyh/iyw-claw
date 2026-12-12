use serde_json::Value;

use crate::models::AgentType;

pub(crate) fn incompatibility(agent: AgentType, spec: &Value) -> Option<String> {
    if agent == AgentType::Codex && !crate::internal_xinghe_worker::is_desktop_agent(agent) {
        return Some("服务端星河尚未提供对话级连接器隔离，请使用桌面内置星河".into());
    }
    if agent != AgentType::Codex
        && spec["cwd"].as_str().is_some_and(|cwd| !cwd.is_empty())
        && !can_project_node_cwd(spec)
    {
        return Some(
            "当前智能体的 ACP MCP 注入不能保留工作目录，请选用内置星河或无 cwd 的选项".into(),
        );
    }
    if !agent_supports_conversation_mcp(agent) {
        return Some("当前智能体尚未提供对话级连接器隔离，请切换到支持的智能体".into());
    }
    if agent == AgentType::Codex && spec["type"].as_str() == Some("sse") {
        return Some("内置星河不支持旧版 HTTP+SSE，请选用 Streamable HTTP 或 STDIO".into());
    }
    if spec["iyw_market"]["auth_mode"].as_str() == Some("oauth") && agent != AgentType::Codex {
        return Some("此 OAuth 连接器需要支持原生 MCP 授权的内置星河".into());
    }
    if !publisher_supports_agent(agent, spec) {
        return Some("发布者未声明此连接器兼容当前智能体".into());
    }
    None
}

// ACP stdio 没有 cwd 字段。仅处理绝对 Node 脚本入口，让原进程在加载入口前切换目录。
fn can_project_node_cwd(spec: &Value) -> bool {
    let command = std::path::Path::new(spec["command"].as_str().unwrap_or_default());
    let program = command.file_name().and_then(|name| name.to_str());
    let entry = spec["args"].get(0).and_then(Value::as_str).map(std::path::Path::new);
    spec["type"] == "stdio"
        && matches!(program, Some("node" | "node.exe"))
        && spec["cwd"].as_str().is_some_and(|cwd| std::path::Path::new(cwd).is_absolute())
        && entry.is_some_and(|path| path.is_absolute()
            && matches!(path.extension().and_then(|ext| ext.to_str()), Some("js" | "cjs" | "mjs")))
        && (spec["env"].is_null() || spec["env"].is_object())
        && spec["env"].get("IYW_ACP_NODE_CWD").is_none()
}

pub(crate) fn project_cwd(agent: AgentType, spec: &mut Value) {
    if agent == AgentType::Codex || !can_project_node_cwd(spec) {
        return;
    }
    let cwd = spec.as_object_mut().expect("validated Node spec").remove("cwd");
    spec["env"]["IYW_ACP_NODE_CWD"] = cwd.expect("validated absolute cwd");
    let args = spec["args"].as_array_mut().expect("validated script arguments");
    args.insert(0, serde_json::json!("--import=data:text/javascript,process.chdir(process.env.IYW_ACP_NODE_CWD)%3Bdelete%20process.env.IYW_ACP_NODE_CWD"));
}

fn agent_supports_conversation_mcp(agent: AgentType) -> bool {
    matches!(
        agent,
        AgentType::Codex
            | AgentType::ClaudeCode
            | AgentType::OpenCode
            | AgentType::Gemini
            | AgentType::Cline
            | AgentType::CodeBuddy
    )
}

fn publisher_supports_agent(agent: AgentType, spec: &Value) -> bool {
    let Some(agents) = spec["iyw_market"]["agents"]
        .as_array()
        .filter(|items| !items.is_empty())
    else {
        return true;
    };
    let wire = agent.as_wire();
    agents
        .iter()
        .any(|value| value.as_str() == Some(wire.as_ref()))
}
