use crate::{composer_plugin::Plugin, composer_sources::LocalSkill, service::Service};
use serde_json::{json, Value};

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Skill,
    Plugin,
}

#[derive(Clone)]
pub(crate) enum Choice {
    Skill(LocalSkill),
    Plugin(Plugin),
}

impl Choice {
    pub(crate) fn label(&self) -> &str {
        match self {
            Self::Skill(s) => &s.label,
            Self::Plugin(p) => &p.label,
        }
    }
    pub(crate) fn slug(&self) -> &str {
        match self {
            Self::Skill(s) => &s.id,
            Self::Plugin(p) => &p.plugin_slug,
        }
    }
    pub(crate) fn description(&self) -> &str {
        match self {
            Self::Skill(skill) => &skill.description,
            Self::Plugin(_) => "使用插件工具",
        }
    }
}

pub(crate) fn fetch(
    api: &Service,
    (kind, agent, workspace): (Kind, &str, Option<String>),
) -> Result<Vec<Choice>, String> {
    let mut choices = match kind {
        Kind::Skill => {
            let data: Value = api.call(
                "acp_list_agent_skills",
                json!({"agentType":agent,"workspacePath":workspace}),
            )?;
            data["skills"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|s| s["enabled"] == true && s["read_only"] != true && s["id"] != "using-superpowers")
                .filter_map(|s| {
                    let id = s["id"].as_str()?.to_owned();
                    let label = s["name"]
                        .as_str()
                        .filter(|n| !n.is_empty())
                        .unwrap_or(&id)
                        .to_owned();
                    let description = s["description"].as_str().unwrap_or_default().to_owned();
                    Some(Choice::Skill(LocalSkill { id, label, description }))
                })
                .collect::<Vec<_>>()
        }
        Kind::Plugin => plugins(api, workspace)?
            .into_iter()
            .map(Choice::Plugin)
            .collect(),
    };
    if matches!(kind, Kind::Plugin) { choices.sort_by(|a,b| a.label().cmp(b.label())); }
    choices.dedup_by(|a, b| a.slug() == b.slug());
    Ok(choices)
}

fn plugins(api: &Service, workspace: Option<String>) -> Result<Vec<Plugin>, String> {
    let data: Vec<Plugin> = api.call(
        "plugin_app_catalog",
        json!({"request":{"conversationId":null,"includePlugins":true}}),
    )?;
    let mut groups: std::collections::BTreeMap<_, _> =
        data.into_iter().map(|p| (p.plugin_id.clone(), p)).collect();
    let inventory: Value = api.call("skill_inventory_list", json!({"workspacePath":workspace}))?;
    for observation in inventory["skills"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|s| s["observations"].as_array().into_iter().flatten())
    {
        if let Some(plugin) = from_observation(observation) {
            groups.entry(plugin.plugin_id.clone()).or_insert(plugin);
        }
    }
    for plugin in groups.values_mut() {
        if plugin.plugin_slug == "iyw-openfilm" {
            plugin.label = "OpenFilm Studio".into();
        }
    }
    Ok(groups.into_values().collect())
}

fn from_observation(value: &Value) -> Option<Plugin> {
    let id = value["marketSkillId"].as_str()?.to_owned();
    let slug = value["pluginSlug"].as_str()?.to_owned();
    let version = value["installedVersion"].as_str()?.to_owned();
    Some(Plugin {
        plugin_id: id,
        plugin_slug: slug.clone(),
        label: slug,
        version,
    })
}
