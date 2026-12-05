// 与原前端 agent-runtime-error / request-host-diagnostics 的具体原因优先级一致。
pub(crate) struct RequestError {
    pub title: &'static str,
    pub detail: String,
    pub diagnose: bool,
}

#[path = "request_error_rules.rs"]
mod rules;
use rules::RULES;

impl RequestError {
    pub fn read(raw: &str) -> Self {
        let lower = raw
            .to_lowercase()
            .replace(['\"', '\''], "")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let precise=crate::fusion_error::text(raw);
        let (title, diagnose) = precise.map(|code|(crate::fusion_error::title(code),false)).unwrap_or_else(||RULES
            .iter()
            .find(|(patterns, _, _)| patterns.iter().any(|p| lower.contains(p)))
            .map(|(_, title, diagnose)| (*title, *diagnose))
            .unwrap_or_else(|| http_error(&lower)));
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
        Some(529) => ("模型当前繁忙，请稍后重试或更换模型。", true),
        Some(500..=599) => ("服务暂时不可用，请稍后重试。", true),
        _ => ("请求失败，请稍后重试。", false),
    }
}

pub(crate) fn sanitize(raw: &str) -> String {
    const MAX_DETAIL_CHARS: usize = 4096;
    raw.lines()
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
        .collect()
}
