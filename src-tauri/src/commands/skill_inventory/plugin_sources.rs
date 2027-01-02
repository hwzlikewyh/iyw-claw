use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use sea_orm::DatabaseConnection;

use super::types::LogicalSkillInventoryItem;
use crate::acp::error::AcpError;
use crate::commands::skill_market::{plugin_platforms, SkillPluginManifest};
use crate::db::service::plugin_installation_service;
use crate::plugin_runtime::registry::{self, PluginDescriptor};

pub(super) fn valid_component_origin(
    marker: &crate::commands::acp::MarketSkillMarker,
    skill_id: &str,
) -> bool {
    match (&marker.plugin_slug, &marker.plugin_component_key) {
        (Some(slug), Some(key)) => {
            marker.slug == skill_id
                && (skill_id == key
                    || skill_id == crate::acp::skill_package::plugin_skill_id(slug, key))
        }
        (None, None) => marker.package_type != "plugin",
        _ => false,
    }
}

// 不能把丢失的技能误认成没有技能的应用。允许旧版安装使用组件名作为目录。
pub(crate) fn installed_skills_present(plugin: &PluginDescriptor) -> bool {
    use crate::commands::acp::{read_market_skill_marker, shared_skills_dir, validate_skill_id};
    let root = shared_skills_dir();
    plugin
        .manifest
        .components
        .iter()
        .filter(|item| item.kind == "skill")
        .all(|item| {
            let id = crate::acp::skill_package::plugin_skill_id(&plugin.slug, &item.key);
            let source = root.join(&id);
            let source = if source.exists() {
                source
            } else if let Ok(legacy) = validate_skill_id(&item.key) {
                root.join(legacy)
            } else {
                return false;
            };
            source.join("SKILL.md").is_file()
                && read_market_skill_marker(&source).is_some_and(|marker| {
                    source.file_name() == Some(std::ffi::OsStr::new(&marker.slug))
                        && marker.skill_id == plugin.market_skill_id
                        && marker.installed_version == plugin.version
                        && marker.plugin_slug.as_ref() == Some(&plugin.slug)
                        && marker.plugin_component_key.as_ref() == Some(&item.key)
                })
        })
}

pub(super) async fn apply_plugin_availability(
    conn: &DatabaseConnection,
    skills: &mut [LogicalSkillInventoryItem],
) -> Result<(), AcpError> {
    registry::reconcile_global(conn)
        .await
        .map_err(|error| AcpError::protocol(error.to_string()))?;
    let runtime = registry::global_snapshot();
    let installations = plugin_installation_service::list_installations(conn)
        .await
        .map_err(|error| AcpError::protocol(error.to_string()))?;
    let available = installations
        .into_iter()
        .filter(|value| matches!(value.status.as_str(), "installed" | "degraded"))
        .filter(|value| Path::new(&value.install_root).is_dir())
        .filter(|value| {
            runtime
                .as_ref()
                .map_or(value.schema_version < 2, |snapshot| {
                    snapshot.plugins.get(&value.slug).is_some_and(|plugin| {
                        plugin.market_skill_id == value.market_skill_id
                            && plugin.version == value.version
                            && plugin.available
                    })
                })
        })
        .filter_map(|value| {
            let manifest =
                serde_json::from_str::<SkillPluginManifest>(&value.manifest_json).ok()?;
            if !plugin_platforms::supported_current(&manifest.platforms) {
                return None;
            }
            let keys = manifest
                .components
                .into_iter()
                .filter(|c| c.kind == "skill")
                .map(|c| c.key)
                .collect::<BTreeSet<_>>();
            Some((
                value.slug,
                (value.market_skill_id.to_string(), value.version, keys),
            ))
        })
        .collect::<BTreeMap<_, _>>();
    for skill in skills {
        check_sources(skill, &available);
    }
    Ok(())
}

type Sources = BTreeMap<String, (String, String, BTreeSet<String>)>;

fn check_sources(skill: &mut LogicalSkillInventoryItem, available: &Sources) {
    let primary = super::group::primary_observations(&skill.observations);
    for observation in primary {
        let Some(slug) = &observation.plugin_slug else {
            continue;
        };
        let Some((id, version, keys)) = available.get(slug) else {
            skill.plugin_available = false;
            skill.stale_market_record = true;
            break;
        };
        skill.stale_market_record |= observation.market_skill_id.as_ref() != Some(id)
            || observation.installed_version.as_ref() != Some(version)
            || !observation
                .plugin_component_key
                .as_ref()
                .is_some_and(|key| keys.contains(key));
    }
}
