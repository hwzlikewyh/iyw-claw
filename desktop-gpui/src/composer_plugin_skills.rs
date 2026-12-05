use super::*;
use std::collections::BTreeMap;

type SkillStates = BTreeMap<(String, String), bool>;

pub(super) fn instruction(plugin: &Plugin, api: &Service, target: (&str, &str)) -> Result<String, String> {
    let current = states(plugin, api, target)?;
    if current.values().any(|enabled| !enabled) {
        return Err("插件技能尚未在当前智能体生效，请重新选择后重试".into());
    }
    verify_agent_skills(api, target, &current)?;
    let prefix = if target.0 == "codex" { "$" } else { "/" };
    let ids: std::collections::BTreeSet<_> = current.keys().map(|(id, _)| id)
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)))
        .collect();
    let mut instruction = plugin.instruction();
    if !ids.is_empty() {
        let references = ids.iter().map(|id| format!("{prefix}{id}")).collect::<Vec<_>>().join(" ");
        instruction.push_str(&format!("本次可用技能 {references}。"));
    }
    Ok(instruction)
}

fn verify_agent_skills(
    api: &Service,
    (agent, workspace): (&str, &str),
    skills: &SkillStates,
) -> Result<(), String> {
    if skills.is_empty() {
        return Ok(());
    }
    let visible: Value = api.call(
        "acp_list_agent_skills",
        json!({"agentType":agent,"workspacePath":workspace}),
    )?;
    let entries = visible["skills"].as_array().ok_or("无法读取当前智能体的插件技能")?;
    for (id, scope) in skills.keys() {
        if !entries.iter().any(|entry| {
            entry["id"] == *id && entry["scope"] == *scope && entry["enabled"] == true
        }) {
            return Err(format!("插件技能 {id} 尚未出现在当前智能体中，请重新选择后重试"));
        }
    }
    Ok(())
}

fn states(plugin: &Plugin, api: &Service, (agent, workspace): (&str, &str)) -> Result<SkillStates, String> {
    let inventory: Value = api.call("skill_inventory_list", json!({"workspacePath":workspace}))?;
    let mut states = SkillStates::new();
    for skill in inventory["skills"].as_array().ok_or("插件技能库存格式无效")? {
        let observations = skill["observations"].as_array().ok_or("插件技能来源缺失")?;
        let Some(source) = observations
            .iter()
            .find(|o| o["marketSkillId"] == plugin.plugin_id && o["pluginSlug"] == plugin.plugin_slug)
        else {
            continue;
        };
        let id = skill["skillId"].as_str().ok_or("插件技能标识缺失")?;
        let scope = skill["scope"].as_str().ok_or("插件技能作用域缺失")?;
        if skill["pluginAvailable"] != true
            || skill["conflict"] == true
            || skill["duplicate"] == true
            || skill["staleMarketRecord"] == true
            || source["installedVersion"].as_str().is_some_and(|v| v != plugin.version)
        {
            return Err(format!("插件技能 {id} 的安装状态已变化，请在能力市场检查后重试"));
        }
        let enabled = skill["agentStates"]
            .as_array()
            .ok_or("智能体技能状态缺失")?
            .iter()
            .find(|s| s["agentType"] == agent)
            .is_some_and(|s| s["actualEnabled"] == true && s["effectiveEnabled"] == true);
        states.insert((id.into(), scope.into()), enabled);
    }
    Ok(states)
}

pub(super) fn prepare(plugin: &Plugin, api: &Service, target: (&str, &str)) -> Result<(), String> {
    let initial = states(plugin, api, target)?;
    if initial.values().all(|enabled| *enabled) {
        return Ok(());
    }
    let (agent, workspace) = target;
    for ((id, scope), _) in initial.iter().filter(|(_, enabled)| !**enabled) {
        let result: Value = api.call(
            "skill_activation_set",
            json!({"request":{
                "skillId":id, "scope":scope, "agentType":agent, "workspacePath":workspace,
                "enabled":true, "expectedRevision":null, "syncMode":null
            }}),
        )?;
        if let Some(error) = result["error"].as_str().filter(|e| !e.is_empty()) {
            return Err(format!("插件技能 {id} 启用失败：{error}"));
        }
    }
    let current = states(plugin, api, target)?;
    if !initial.keys().eq(current.keys()) || current.values().any(|enabled| !enabled) {
        return Err("插件技能尚未在当前智能体生效，请检查安装状态后重试".into());
    }
    Ok(())
}
