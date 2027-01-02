use std::collections::{BTreeMap, BTreeSet};

use crate::models::agent::AgentType;

use super::types::{
    LogicalSkillInventoryItem, SkillAgentState, SkillInventoryOwnership, SkillInventoryStatus,
    SkillObservation,
};

const ROUTING_DESCRIPTION_MAX_CHARS: usize = 240;

struct LogicalAnalysis {
    conflict: bool,
    duplicate: bool,
    stale_market_record: bool,
    status: SkillInventoryStatus,
    agent_states: Vec<SkillAgentState>,
}

pub(super) fn group_logical_skills(
    observations: Vec<SkillObservation>,
) -> Vec<LogicalSkillInventoryItem> {
    let mut grouped: BTreeMap<String, Vec<SkillObservation>> = BTreeMap::new();
    for observation in observations {
        let scope = match observation.scope {
            crate::acp::types::AgentSkillScope::Global => "global",
            crate::acp::types::AgentSkillScope::Project => "project",
        };
        grouped
            .entry(format!("{scope}:{}", observation.skill_id))
            .or_default()
            .push(observation);
    }
    let central = crate::commands::acp::shared_skills_dir();
    let root = super::scan::display_path(&central);
    grouped
        .into_iter()
        .map(|(_, values)| {
            let mut skill = build_logical(values);
            init_central_reader(&mut skill, &root);
            skill
        })
        .collect()
}

fn build_logical(observations: Vec<SkillObservation>) -> LogicalSkillInventoryItem {
    let primary = primary_observations(&observations);
    let analysis = analyze_primary_observations(&primary);
    let first = primary[0];
    let dependencies = primary
        .iter()
        .flat_map(|value| value.dependencies.iter().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let routing_description_chars = first.routing.as_ref().map_or_else(
        || {
            first
                .description
                .as_deref()
                .map(|value| value.chars().count())
                .unwrap_or_default()
        },
        crate::acp::skill_routing::SkillRoutingCard::character_count,
    );
    LogicalSkillInventoryItem {
        skill_id: first.skill_id.clone(),
        scope: first.scope,
        name: first.name.clone(),
        description: first.description.clone(),
        routing: first.routing.clone(),
        routing_status: first.routing_status,
        routing_error: first.routing_error.clone(),
        routing_description_chars,
        routing_description_over_limit: routing_description_chars > ROUTING_DESCRIPTION_MAX_CHARS,
        status: analysis.status,
        duplicate: analysis.duplicate,
        conflict: analysis.conflict,
        local_only: primary.iter().all(|value| value.market_skill_id.is_none()),
        plugin_available: true,
        stale_market_record: analysis.stale_market_record,
        dependencies,
        observations,
        agent_states: analysis.agent_states,
    }
}

fn analyze_primary_observations(primary: &[&SkillObservation]) -> LogicalAnalysis {
    let hashes = primary
        .iter()
        .filter_map(|value| value.content_tree_hash.as_ref())
        .collect::<BTreeSet<_>>();
    let conflict = hashes.len() > 1;
    let sources = primary
        .iter()
        .filter(|value| {
            value
                .locations
                .iter()
                .all(|location| location.projection_source.is_none())
        })
        .count();
    let duplicate = !conflict && hashes.len() == 1 && sources > 1;
    let agent_states = collect_agent_states(&primary);
    let read_only = primary.iter().all(|value| value.read_only);
    let unreadable = primary
        .iter()
        .all(|value| value.content_tree_hash.is_none());
    let stale_market_record = primary
        .iter()
        .any(|value| value.market_content_matches == Some(false));
    LogicalAnalysis {
        duplicate,
        conflict,
        stale_market_record,
        status: inventory_status(
            conflict,
            duplicate,
            read_only,
            stale_market_record,
            unreadable,
            &agent_states,
        ),
        agent_states,
    }
}

pub(super) fn primary_observations(observations: &[SkillObservation]) -> Vec<&SkillObservation> {
    let writable = observations
        .iter()
        .filter(|value| !value.read_only)
        .collect::<Vec<_>>();
    if !writable.is_empty() {
        return writable;
    }
    let managed = observations
        .iter()
        .filter(|value| value.ownership != SkillInventoryOwnership::AgentBuiltin)
        .collect::<Vec<_>>();
    if managed.is_empty() {
        observations.iter().collect()
    } else {
        managed
    }
}

fn central_source<'a>(
    skill: &'a LogicalSkillInventoryItem,
    central: &str,
) -> Option<&'a SkillObservation> {
    if skill.scope != crate::acp::types::AgentSkillScope::Global {
        return None;
    }
    primary_observations(&skill.observations)
        .into_iter()
        .find(|item| {
            item.locations.iter().any(|location| {
                location.root == central
                    && location.projection_source.is_none()
                    && location.agent_types.contains(&AgentType::Codex)
            })
        })
}

// 旧链接不能覆盖中央源的默认开关。损坏的发布标记仅阻止本技能及依赖它的技能。
fn init_central_reader(skill: &mut LogicalSkillInventoryItem, central: &str) {
    let Some(source) = central_source(skill, central) else {
        return;
    };
    let targeted = source
        .locations
        .iter()
        .any(|loc| loc.root == central && loc.enabled);
    let path = std::path::Path::new(central).join(&skill.skill_id);
    let published = crate::commands::acp::shared_skill_publish_enabled(&path, &skill.skill_id);
    let Some(state) = skill
        .agent_states
        .iter_mut()
        .find(|s| s.agent_type == AgentType::Codex)
    else {
        return;
    };
    state.actual_enabled = match published {
        Ok(enabled) => targeted && enabled,
        Err(_) => {
            state
                .blocked_reasons
                .push(format!("invalid_publish_state:{}", skill.skill_id));
            false
        }
    };
}

// 直读目录的禁用清单由最终策略生成。其他目录仍核验物理投放。
pub(super) fn sync_central_reader(skill: &mut LogicalSkillInventoryItem, central: &str) {
    let Some(source) = central_source(skill, central) else {
        return;
    };
    let readable = source.content_tree_hash.is_some();
    let Some(state) = skill
        .agent_states
        .iter_mut()
        .find(|s| s.agent_type == AgentType::Codex)
    else {
        return;
    };
    // 此处表示下次读取技能目录时可用，不代表已经在运行的会话热重载完成。
    state.actual_enabled = readable && state.effective_enabled;
}

fn collect_agent_states(observations: &[&SkillObservation]) -> Vec<SkillAgentState> {
    let mut states: BTreeMap<AgentType, (bool, usize)> = BTreeMap::new();
    for location in observations.iter().flat_map(|value| &value.locations) {
        for agent_type in &location.agent_types {
            let state = states.entry(*agent_type).or_default();
            state.0 |= location.enabled;
            state.1 += 1;
        }
    }
    states
        .into_iter()
        .map(|(agent_type, (enabled, location_count))| SkillAgentState {
            agent_type,
            requested_enabled: None,
            effective_enabled: enabled,
            actual_enabled: enabled,
            required_by: Vec::new(),
            blocked_reasons: Vec::new(),
            location_count,
        })
        .collect()
}

fn inventory_status(
    conflict: bool,
    duplicate: bool,
    read_only: bool,
    stale_market_record: bool,
    unreadable: bool,
    states: &[SkillAgentState],
) -> SkillInventoryStatus {
    if conflict {
        return SkillInventoryStatus::Conflict;
    }
    if duplicate {
        return SkillInventoryStatus::Duplicate;
    }
    if unreadable {
        return SkillInventoryStatus::Unreadable;
    }
    if stale_market_record {
        return SkillInventoryStatus::StaleMarketRecord;
    }
    if read_only {
        return SkillInventoryStatus::AgentBuiltin;
    }
    if states.iter().any(|state| !state.blocked_reasons.is_empty()) {
        return SkillInventoryStatus::Blocked;
    }
    if states
        .iter()
        .any(|state| state.effective_enabled != state.actual_enabled)
    {
        return SkillInventoryStatus::OutOfSync;
    }
    let enabled = states.iter().filter(|state| state.actual_enabled).count();
    if enabled == 0 {
        SkillInventoryStatus::InstalledInactive
    } else if enabled == states.len() {
        SkillInventoryStatus::InstalledActive
    } else {
        SkillInventoryStatus::Partial
    }
}

pub(super) fn refresh_inventory_status(skill: &mut LogicalSkillInventoryItem) {
    let primary = primary_observations(&skill.observations);
    skill.status = inventory_status(
        skill.conflict,
        skill.duplicate,
        primary.iter().all(|value| value.read_only),
        skill.stale_market_record,
        primary
            .iter()
            .all(|value| value.content_tree_hash.is_none()),
        &skill.agent_states,
    );
}
