use std::fs;
use std::path::Path;

use super::{AgentSkillItem, RawLocation, SkillStorageKind};
use crate::acp::types::AgentSkillLayout;
use crate::commands::acp::{read_market_skill_marker, MarketSkillMarker};
use crate::models::AgentType;

// 星河用 extra_skill_roots 读取中央目录，旧 profile 链接会被清理。
pub(super) fn central_location(root: &Path, path: &Path, item: AgentSkillItem) -> RawLocation {
    let mut location = raw_location(root, path, item);
    if !location.enabled || location.projection_source.is_some() {
        return location;
    }
    let targets = read_market_skill_marker(path).and_then(|marker| marker.agent_types);
    // 安装目标只决定默认值。即使默认关闭，也要登记到直读清单，供启动时明确禁用。
    let targeted = targets.is_none_or(|agents| agents.contains(&AgentType::Codex));
    location.agent_types.push(AgentType::Codex);
    location.enabled = targeted;
    location
}

// 同一插件的多个组件共用市场编号，正文一样也不能串用其他组件的目录。
pub(super) fn market_matches(
    location: &RawLocation,
    marker: Option<&MarketSkillMarker>,
    hash: Option<&String>,
) -> Option<bool> {
    let Some(marker) = marker else {
        return location.item.market_managed.then_some(false);
    };
    if !super::super::plugin_sources::valid_component_origin(marker, &location.item.id) {
        return Some(false);
    }
    let value = hash?;
    let expected = &marker.content_sha256;
    Some(
        value.eq_ignore_ascii_case(expected)
            || crate::acp::skill_tree_hash::hash_skill_path_before_description_repair(
                location.item.layout,
                &location.canonical_path,
            )
            .is_some_and(|original| original.eq_ignore_ascii_case(expected)),
    )
}

pub(super) fn raw_location(root: &Path, path: &Path, item: AgentSkillItem) -> RawLocation {
    RawLocation {
        enabled: item.enabled,
        item,
        root: root.to_path_buf(),
        canonical_path: fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()),
        agent_types: Vec::new(),
        projection_source: managed_copy_source(path),
    }
}

pub(super) fn identify_skill(
    path: &Path,
    kind: SkillStorageKind,
) -> Option<(String, AgentSkillLayout)> {
    if path.is_dir() && path.join("SKILL.md").is_file() {
        return path
            .file_name()
            .and_then(|name| name.to_str())
            .map(|id| (id.to_string(), AgentSkillLayout::SkillDirectory));
    }
    if matches!(kind, SkillStorageKind::SkillDirectoryOrMarkdownFile)
        && path.is_file()
        && path.extension()?.eq_ignore_ascii_case("md")
    {
        return path
            .file_stem()
            .and_then(|name| name.to_str())
            .map(|id| (id.to_string(), AgentSkillLayout::MarkdownFile));
    }
    None
}

fn managed_copy_source(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path.join(".iyw-claw-managed-copy.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    value.get("source_path")?.as_str().map(ToOwned::to_owned)
}
