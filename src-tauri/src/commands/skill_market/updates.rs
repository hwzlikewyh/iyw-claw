pub(super) mod compatibility;

use super::plugin_install_context::MarketInstallPlanExecution;
use super::types::{parse_id, SkillInstallPlan, SkillPackageType};
use super::{
    install, install_plan, SkillPluginManifest, SkillUpdateCandidate, SkillUpdateCheckItem,
};
use crate::app_error::AppCommandError;
use crate::commands::{
    acp,
    update_center::{newer, stale, Inventory, Item, Kind, Target},
};
use crate::db::service::plugin_installation_service as plugins;
use futures_util::{stream, StreamExt};
use sea_orm::DatabaseConnection;
use std::collections::{BTreeMap, HashMap};

const BATCH: usize = 256;

async fn installed(conn: &DatabaseConnection) -> Result<HashMap<i64, String>, AppCommandError> {
    let mut local = acp::installed_market_skill_versions();
    for plugin in plugins::list_installations(conn)
        .await
        .map_err(AppCommandError::db)?
    {
        local.insert(plugin.market_skill_id, plugin.version);
    }
    Ok(local)
}

fn target_for(
    candidate: SkillUpdateCandidate,
    local: &HashMap<i64, String>,
) -> Option<(i64, Target, Option<String>)> {
    let id = parse_id(&candidate.id).ok()?;
    let from = local.get(&id)?;
    let version = candidate.current_version?;
    if !newer(from, &version) || super::auto_update::pinned_by_installed_skill(id, &version) {
        return None;
    }
    let kind = if candidate.package_type == Some(SkillPackageType::Plugin) {
        Kind::Plugin
    } else {
        Kind::Skill
    };
    let target = Target {
        kind,
        id: candidate.id,
        installed: from.clone(),
        version,
    };
    Some((id, target, candidate.slug))
}

pub(crate) async fn inventory(conn: &DatabaseConnection) -> Result<Inventory, AppCommandError> {
    let mut result = collect_inventory(conn).await?;
    compatibility::annotate(conn, &mut result.items).await;
    Ok(result)
}

async fn collect_inventory(conn: &DatabaseConnection) -> Result<Inventory, AppCommandError> {
    let local = installed(conn).await?;
    let inputs = local
        .iter()
        .map(|(id, version)| SkillUpdateCheckItem {
            id: id.to_string(),
            installed_version: version.clone(),
        })
        .collect::<Vec<_>>();
    let mut rows = BTreeMap::new();
    let mut incomplete = false;
    for batch in inputs.chunks(BATCH) {
        let check = super::check_updates_core(conn, batch.to_vec()).await?;
        for candidate in check
            .items
            .into_iter()
            .filter(|c| c.status == "update_available")
        {
            let Some((id, target, slug)) = target_for(candidate, &local) else {
                continue;
            };
            match describe(conn, &target).await {
                Ok(item) => {
                    rows.insert(id, item);
                }
                Err(error) if compatibility::blocked(&error) => {
                    rows.insert(id, compatibility::item(target, slug, &error));
                }
                Err(error) => {
                    incomplete = true;
                    tracing::warn!(skill_id = id, code = ?error.code, "[update-center] market plan unavailable");
                }
            }
        }
    }
    Ok(Inventory {
        items: rows.into_values().collect(),
        incomplete,
        ..Default::default()
    })
}

async fn plan(
    conn: &DatabaseConnection,
    target: &Target,
) -> Result<SkillInstallPlan, AppCommandError> {
    let id = parse_id(&target.id)?;
    let plan = install::request_install_plan(conn, id, &target.version).await?;
    install_plan::validate_install_plan(&plan, id, &target.version)?;
    for package in &plan.items {
        if let Some(plugin) = &package.plugin {
            super::plugin_platforms::require_current(&plugin.platforms)?;
        }
    }
    Ok(plan)
}

async fn describe(conn: &DatabaseConnection, target: &Target) -> Result<Item, AppCommandError> {
    let plan = plan(conn, target).await?;
    let root = plan.items.last().ok_or_else(stale)?;
    let mut row = Item::new(target.clone(), root.display_name.clone(), "available");
    row.slug = Some(root.slug.clone());
    row.can_download = plan
        .items
        .iter()
        .all(|item| item.download.artifact_size > 0 && !item.download.object_sha256.is_empty());
    if let Err(error) = validate_update(conn, &row.target, &plan).await {
        if error.detail.as_deref() != Some("MARKET_UPDATE_REVIEW") {
            return Err(error);
        }
        row.status = "review";
        row.note = Some(error.message);
        row.can_download = false;
    }
    Ok(row)
}

async fn verify_current(conn: &DatabaseConnection, target: &Target) -> Result<(), AppCommandError> {
    let id = parse_id(&target.id)?;
    let plugin = plugins::find_by_market_skill_id(conn, id)
        .await
        .map_err(AppCommandError::db)?;
    if (target.kind == Kind::Plugin) != plugin.is_some()
        || !newer(&target.installed, &target.version)
    {
        return Err(stale());
    }
    let local = match plugin {
        Some(record) => record.installation.version,
        None => acp::installed_market_skill_versions()
            .remove(&id)
            .ok_or_else(stale)?,
    };
    if local != target.installed
        || super::auto_update::pinned_by_installed_skill(id, &target.version)
    {
        return Err(stale());
    }
    Ok(())
}

pub(super) async fn validate_update(
    conn: &DatabaseConnection,
    target: &Target,
    plan: &SkillInstallPlan,
) -> Result<(), AppCommandError> {
    verify_current(conn, target).await?;
    let root = plan.items.last().ok_or_else(stale)?;
    if (target.kind == Kind::Plugin) != (root.package_type == SkillPackageType::Plugin) {
        return Err(stale());
    }
    if target.kind == Kind::Skill && plan.items.iter().any(|item| item.plugin.is_some()) {
        return Err(review());
    }
    for item in plan.items.iter().filter(|i| i.plugin.is_some()) {
        let manifest = item.plugin.as_ref().ok_or_else(stale)?;
        let record = plugins::find_by_market_skill_id(conn, parse_id(&item.skill_id)?)
            .await
            .map_err(AppCommandError::db)?
            .ok_or_else(review)?;
        let old: SkillPluginManifest =
            serde_json::from_str(&record.installation.manifest_json).map_err(|_| review())?;
        let scope = crate::commands::mcp_cli_config::account_scope(conn).await?;
        if super::plugin_history::local::pointer(&record)?.is_none_or(|p| p.account_scope != scope)
            || old.permissions != manifest.permissions
            || old.bindings != manifest.bindings
            || old.components != manifest.components
            || old.targets != manifest.targets
            || (item.skill_id != target.id && item.version != record.installation.version)
        {
            return Err(review());
        }
    }
    Ok(())
}

fn review() -> AppCommandError {
    AppCommandError::invalid_input("插件权限、配置或依赖发生变化，请到能力市场确认后更新")
        .with_detail("MARKET_UPDATE_REVIEW")
}

pub(super) async fn commit(
    input: MarketInstallPlanExecution<'_>,
    target: Option<&Target>,
) -> Result<(), AppCommandError> {
    let Some(target) = target else {
        return super::plugin_install::install_market_plan(input).await;
    };
    let _operation = crate::plugin_runtime::registry::lock_mutation().await;
    verify_current(input.conn, target).await?;
    if !input.agent_types.is_empty()
        && super::local_install_targets(input.conn, input.root_skill_id).await? != input.agent_types
    {
        return Err(stale());
    }
    super::plugin_install::install_market_plan_locked(input).await
}

pub(crate) async fn operate(
    conn: &DatabaseConnection,
    target: &Target,
    prepare_only: bool,
) -> Result<String, AppCommandError> {
    let id = parse_id(&target.id)?;
    verify_current(conn, target).await?;
    let check = SkillUpdateCheckItem {
        id: target.id.clone(),
        installed_version: target.installed.clone(),
    };
    let current = super::check_updates_core(conn, vec![check]).await?;
    if !current.items.iter().any(|c| {
        c.id == target.id
            && c.status == "update_available"
            && c.current_version.as_ref() == Some(&target.version)
    }) {
        return Err(stale());
    }
    if prepare_only {
        let plan = plan(conn, target).await?;
        validate_update(conn, target, &plan).await?;
        super::update_cache::prepare(conn, &plan).await?;
        return Ok("downloaded".into());
    }
    let targets = super::local_install_targets(conn, id).await?;
    install::install_checked(
        conn,
        (target.id.clone(), target.version.clone(), targets),
        Some(target),
    )
    .await?;
    Ok("active".into())
}

pub(super) async fn prepare_plugin(conn: &DatabaseConnection, row: &super::SkillUpdateCandidate) {
    let (Some(installed), Some(version)) = (&row.installed_version, &row.current_version) else {
        return;
    };
    let target = Target {
        kind: Kind::Plugin,
        id: row.id.clone(),
        installed: installed.clone(),
        version: version.clone(),
    };
    prepare_item(conn, target, true).await;
}

async fn prepare_item(conn: &DatabaseConnection, target: Target, auto_update: bool) {
    let Ok(_guard) = crate::commands::update_center::prefetch_slot().await else {
        return;
    };
    let Ok(settings) =
        crate::commands::system_settings::load_skill_auto_update_settings(conn).await
    else {
        return;
    };
    if !(settings.download_only || (auto_update && settings.enabled)) {
        return;
    }
    if let Err(error) = operate(conn, &target, true).await {
        if compatibility::blocked(&error) {
            return;
        }
        tracing::warn!(kind=?target.kind, code=?error.code, "[update-center] market preparation deferred");
    }
}

pub(crate) async fn prepare_background(conn: &DatabaseConnection) {
    let Ok(items) = collect_inventory(conn).await else {
        return;
    };
    let pending = items.items.into_iter().filter(|i| i.can_download);
    stream::iter(pending)
        .for_each_concurrent(crate::commands::update_center::PREFETCH_LIMIT, |item| {
            prepare_item(conn, item.target, false)
        })
        .await;
}
