// 与原前端 agent-runtime-error / request-host-diagnostics 的具体原因优先级一致。
pub(crate) struct RequestError {
    pub title: &'static str,
    pub detail: String,
    pub diagnose: bool,
}

#[path = "request_content_error.rs"]
mod content;
#[path = "request_error_rules.rs"]
mod rules;
use rules::RULES;

impl RequestError {
    pub fn read(raw: &str) -> Self {
        if raw.contains("remote_policy_unknown_agent") || raw.contains("remote_policy_denied") {
            return Self {
                title: "当前空间尚未授权使用此智能体。", detail: "请选择已获授权的智能体，或请空间管理员检查智能体权限。".into(),
                diagnose: false,
            };
        }
        if raw.contains("远山尚未确认模型") || raw.contains("远山未确认所选模型")
            || raw.contains("was not confirmed by the Agent")
        {
            return Self {
                title: "未能确认所选模型，消息未发送。",
                detail: "请重新选择可用模型后重试，草稿已保留。".into(),
                diagnose: false,
            };
        }
        if raw.contains("Claude native binary not found")
            || raw.contains("Claude Code native binary not found")
            || raw.contains("远山 is not installed")
        {
            return Self {
                title: "远山的本地运行组件缺失。",
                detail: "请到「设置 → 智能体 → 远山」刷新检测，安装或修复后再重试。".into(),
                diagnose: false,
            };
        }
        if let Some(title) = connection_error(raw) {
            return Self { title, detail: "重新连接后可以在当前会话继续。".into(), diagnose: false };
        }
        Self::classify(raw)
    }

    fn classify(raw: &str) -> Self {
        let lower = raw
            .to_lowercase()
            .replace(['\"', '\''], "")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let (title, diagnose) = if let Some(code) = crate::fusion_error::text(raw) {
            (crate::fusion_error::title(code), false)
        } else if let Some(title) = content::classify(&lower) {
            (title, false)
        } else if lower.contains("cloud_gateway_bad_response")
            || (lower.contains("502") && lower.contains("bad gateway")) {
            gateway_bad_response()
        } else {
            RULES.iter()
                .find(|(patterns, _, _)| patterns.iter().any(|p| lower.contains(p)))
                .map(|(_, title, diagnose)| (*title, *diagnose))
                .unwrap_or_else(|| http_error(&lower))
        };
        let upstream_billing = title == "服务暂时不可用，请稍后重试。" && !diagnose;
        Self {
            title,
            detail: if upstream_billing {
                title.into()
            } else {
                sanitize(raw)
            },
            diagnose,
        }
    }
}

pub(crate) fn connection_error(raw: &str) -> Option<&'static str> {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("connection to claude was lost") || lower.contains("connection to claude code was lost") {
        return Some("远山的会话连接已断开。");
    }
    if lower.contains("connection not found:") || lower.contains("会话已断开，请重新连接后设置")
        || (lower.contains("resource not found") && lower.contains("\"sessionid\"")) {
        return Some("当前会话的连接已失效。");
    }
    None
}

pub(crate) fn setting_error(raw: &str) -> String {
    connection_error(raw).map(str::to_owned).unwrap_or_else(|| {
        let message = raw.splitn(3, " · ").last().unwrap_or(raw);
        format!("设置未应用：{}", sanitize(message))
    })
}

fn gateway_bad_response() -> (&'static str, bool) {
    let message = crate::native_language::label(
        "Folder", &["chat","acpConnections","modelNetwork","gateway","badResponse"],
    ).unwrap_or("云端模型网关返回 HTTP 502。可用请求 ID 查询服务端的具体失败原因。");
    (message, true)
}

fn http_error(raw: &str) -> (&'static str, bool) {
    let leading = |value: &str| {
        value
            .trim_start_matches([' ', ':', '=', '\"', '\''])
            .split(|c: char| !c.is_ascii_digit())
            .next()
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|s| (400..600).contains(s))
    };
    let status = leading(raw).or_else(|| {
        [
            "http status",
            "https status",
            "http error",
            "https error",
            "http ",
            "https ",
            "http:",
            "https:",
            "unexpected status",
            "status code",
            "api error",
            "error code",
            " · ",
        ]
        .iter()
        .find_map(|marker| raw.split_once(marker).and_then(|(_, value)| leading(value)))
    });
    match status {
        Some(401) => ("登录或认证失败，请重新登录后重试。", false),
        Some(402) => ("服务暂时不可用，请稍后重试。", false),
        Some(403) => ("当前账号或空间没有访问权限。", false),
        Some(413) => ("消息或附件过大，请减少内容或分批发送。", false),
        Some(400 | 422) => ("模型无法处理本次请求，请调整输入后重试。", false),
        Some(429) => ("请求过于频繁或并发过多，请稍后重试。", false),
        Some(408 | 504) => ("请求超时，请稍后重试。", true),
        Some(502) => gateway_bad_response(),
        Some(529) => ("模型当前繁忙，请稍后重试或更换模型。", true),
        Some(500..=599) => ("服务暂时不可用，请稍后重试。", true),
        _ => ("请求失败，请稍后重试。", false),
    }
}

pub(crate) fn sanitize(raw: &str) -> String {
    const MAX_DETAIL_CHARS: usize = 4096;
    let redacted: String = raw.lines()
        .map(|line| {
            let lower = line.to_lowercase();
            if [
                "bearer ",
                "authorization",
                "api_key",
                "api-key",
                "password",
                "access_token",
                "refresh_token",
            ]
            .iter()
            .any(|word| lower.contains(word))
            {
                return "[含凭据的诊断行已隐藏]".into();
            }
            line.split_whitespace()
                .map(|word| {
                    if word.contains("://") {
                        "[地址已隐藏]"
                    } else {
                        word
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
        .chars()
        .take(MAX_DETAIL_CHARS)
        .collect();
    mask_sdk_name(&redacted)
}

fn mask_sdk_name(text: &str) -> String {
    let mut value = text.to_owned();
    for alias in ["claude code", "claude_code", "claude-code", "claude"] {
        while let Some(offset) = value.to_ascii_lowercase().find(alias) {
            value.replace_range(offset..offset + alias.len(), "远山");
        }
    }
    value
}
