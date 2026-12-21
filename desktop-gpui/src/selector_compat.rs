use crate::selector_data::Setting;
use serde_json::Value;

fn category(id: &str) -> Option<&str> {
    match id {
        "model" => Some("model"),
        "mode" => Some("mode"),
        "reasoning_effort" | "effort" | "thought_level" => Some("thought_level"),
        "collaboration_mode" => Some("collaboration_mode"),
        _ => None,
    }
}
pub(crate) fn live_option<'a>(options: &'a Value, id: &str) -> Option<&'a Value> {
    let rows = options.as_array()?;
    if let Some(option) = rows.iter().find(|item| item["id"] == id) {
        return Some(option);
    }
    let category = category(id)?;
    let mut candidates = rows.iter().filter(|item| item["category"] == category);
    let first = candidates.next()?;
    candidates.next().is_none().then_some(first)
}
pub(crate) fn resolve_session(data: &Value, agent: &str, (id, value): (&str, &str)) -> Option<(String, String)> {
    let options = &data["config_options"];
    if id == "model" && matches!(agent, "codex" | "claude_code")
        && data["model_switch_capability"] == "interactive"
        && data["selectors_ready"] == true
        && data["is_viewer"] != true && data["is_delegation_child"] != true
        && !value.trim().is_empty()
    {
        // 会话快照可能只列出启动时的模型，最新可用范围由宿主网关核验。
        let key = live_option(options, id)?["id"].as_str()?;
        return Some((key.to_owned(), value.to_owned()));
    }
    resolve(options, id, value)
}

pub(crate) fn resolve(options: &Value, id: &str, value: &str) -> Option<(String, String)> {
    let option = live_option(options, id)?;
    let choices = option["kind"]["options"].as_array()?;
    let value = if choices.iter().any(|item| item["value"] == value) {
        value
    } else if option["category"] == "thought_level"
        && choices.len() == 2
        && ["off", "on"]
            .iter()
            .all(|value| choices.iter().any(|item| item["value"] == *value))
    {
        if matches!(value, "off" | "none") {
            "off"
        } else {
            "on"
        }
    } else {
        return None;
    };
    Some((option["id"].as_str()?.to_owned(), value.to_owned()))
}
pub(crate) fn current(options: &Value, (id, value): (&str, &str)) -> bool {
    if id == "model" {
        return live_option(options, id).is_some_and(|item| item["kind"]["current_value"] == value);
    }
    resolve(options, id, value).is_some_and(|(key, value)| {
        live_option(options, &key).is_some_and(|item| item["kind"]["current_value"] == value)
    })
}
pub(crate) fn constrain(mut setting: Setting, options: &Value) -> Option<Setting> {
    let live = live_option(options, &setting.id)?;
    setting
        .options
        .retain(|item| resolve(options, &setting.id, &item.id).is_some());
    if setting.options.is_empty() {
        return None;
    }
    if !setting
        .options
        .iter()
        .any(|item| item.id == setting.current)
    {
        let value = live["kind"]["current_value"].as_str().unwrap_or("");
        setting.current = setting
            .options
            .iter()
            .find(|item| item.id == value)
            .unwrap_or(&setting.options[0])
            .id
            .clone();
    }
    Some(setting)
}
