use super::*;
pub(super) fn messages() -> &'static Value {
    if crate::native_language::english(){return &crate::native_language::catalog()["AcpAgentSettings"];}
    static TEXT: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    TEXT.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/settings-agents-text.json"))
            .expect("settings messages")
    })
}
pub(super) fn label(path: &[&str]) -> String {
    let mut value = messages();
    for part in path {
        value = &value[*part];
    }
    value.as_str().unwrap_or_default().into()
}
pub(super) fn profile(agent: &Value) -> &'static Value {
    &messages()["profiles"][key(agent)]
}
pub(super) fn version_state(agent: &Value, cx: &App) -> (&'static str, Hsla) {
    let muted = Colors::get(cx).muted_fg;
    let Some(installed) = agent["installed_version"]
        .as_str()
        .filter(|v| !v.is_empty())
    else {
        return if agent["available"] == false && agent["distribution_type"] == "binary" {
            ("当前平台不支持", muted)
        } else {
            ("未安装", muted)
        };
    };
    let parse = |v: &str| -> Option<Vec<u64>> {
        if !v.contains('.') {
            return None;
        }
        Some(
            v.trim_start_matches(|c: char| !c.is_ascii_digit())
                .split('.')
                .map(|p| {
                    p.chars()
                        .take_while(char::is_ascii_digit)
                        .collect::<String>()
                        .parse()
                        .unwrap_or(0)
                })
                .collect(),
        )
    };
    let (Some(mut installed), Some(mut latest)) = (
        parse(installed),
        agent["registry_version"].as_str().and_then(parse),
    ) else {
        return ("状态未知", muted);
    };
    let len = installed.len().max(latest.len());
    installed.resize(len, 0);
    latest.resize(len, 0);
    if installed < latest {
        ("可升级", rgb(0xd97706).into())
    } else {
        ("已是最新", rgb(0x10b981).into())
    }
}
