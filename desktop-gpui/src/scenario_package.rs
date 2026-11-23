use crate::{scenario_content::Skill, service::Service};
use serde_json::{json, Value};
use std::collections::HashSet;

impl Service {
    pub(crate) fn prepare_scenario(
        &self,
        skill: &Skill,
        agent: &str,
        workspace: Option<&str>,
    ) -> Result<(), String> {
        let status: Value = self.call("acp_get_agent_status", json!({"agentType":agent}))?;
        if status["enabled"] != true
            || status["available"] != true
            || status["installed_version"]
                .as_str()
                .unwrap_or("")
                .trim()
                .is_empty()
        {
            return Err(format!("请先在设置的智能体页面安装并启用 {agent}"));
        }
        let mut snapshot = self.inventory(workspace)?;
        if !targets(&snapshot, skill, agent) {
            self.call::<Value>(
                "skill_market_install",
                json!({"id":skill.id,"version":skill.version,"agentTypes":[agent]}),
            )?;
            snapshot = self.inventory(workspace)?;
        }
        if !ready(&snapshot, skill, agent) {
            let root = root(&snapshot, skill).ok_or("技能包安装记录不存在")?;
            let result: Value = self.call("skill_activation_set", json!({"request":{
                "skillId":root["skillId"],"scope":root["scope"],"workspacePath":workspace,
                "agentType":agent,"enabled":true,"expectedRevision":snapshot["revision"],"syncMode":null
            }}))?;
            if let Some(error) = result["error"].as_str().filter(|s| !s.is_empty()) {
                return Err(error.into());
            }
            snapshot = self.inventory(workspace)?;
        }
        if !ready(&snapshot, skill, agent) {
            return Err("技能包或依赖未能对当前 Agent 启用".into());
        }
        Ok(())
    }
    fn inventory(&self, workspace: Option<&str>) -> Result<Value, String> {
        self.call("skill_inventory_list", json!({"workspacePath":workspace}))
    }
}
fn root<'a>(snapshot: &'a Value, skill: &Skill) -> Option<&'a Value> {
    snapshot["skills"].as_array()?.iter().find(|s| {
        s["observations"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|o| o["marketSkillId"] == skill.id && o["installedVersion"] == skill.version)
    })
}
fn targets(snapshot: &Value, skill: &Skill, agent: &str) -> bool {
    root(snapshot, skill).is_some_and(|s| {
        s["observations"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|o| o["locations"].as_array().into_iter().flatten())
            .any(|l| {
                l["agentTypes"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|a| a == agent))
            })
    })
}
fn ready(snapshot: &Value, skill: &Skill, agent: &str) -> bool {
    let Some(root) = root(snapshot, skill) else {
        return false;
    };
    let mut pending = vec![root["skillId"].as_str().unwrap_or("")];
    let mut seen = HashSet::new();
    while let Some(id) = pending.pop() {
        if id.is_empty() || !seen.insert(id) {
            continue;
        }
        let Some(item) = snapshot["skills"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|s| s["skillId"] == id)
        else {
            return false;
        };
        if !item["agentStates"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|s| s["agentType"] == agent && s["actualEnabled"] == true)
        {
            return false;
        }
        pending.extend(
            item["dependencies"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        );
    }
    true
}
