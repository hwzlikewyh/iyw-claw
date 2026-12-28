use super::{newer, stale, Host, Inventory, Item, Kind, Target};
use crate::acp::registry;
use crate::acp::version_center::{self, CatalogStore};
use crate::app_error::AppCommandError;
use crate::commands::agent_version_operations as versions;
use crate::db::service::agent_setting_service;
use crate::models::AgentType;
use sea_orm::DatabaseConnection;

type Installed = (AgentType, String, String, Option<String>);

async fn installed(conn: &DatabaseConnection) -> Result<Vec<Installed>, AppCommandError> {
    let settings = agent_setting_service::list(conn)
        .await
        .map_err(AppCommandError::from)?;
    Ok(settings
        .into_iter()
        .filter_map(|setting| {
            let agent = serde_json::from_str::<AgentType>(&setting.agent_type).ok()?;
            if crate::internal_xinghe_worker::is_desktop_agent(agent)
                || !registry::is_executable_identity(agent)
            {
                return None;
            }
            let version = setting.installed_version.filter(|v| !v.is_empty())?;
            Some((
                agent,
                version,
                setting.update_channel,
                setting.pinned_version,
            ))
        })
        .collect())
}

pub(super) async fn inventory(
    conn: &DatabaseConnection,
    catalog: &CatalogStore,
) -> Result<Inventory, AppCommandError> {
    let installed = installed(conn).await?;
    if installed.is_empty() {
        return Ok(Inventory::default());
    }
    let view = match catalog.refresh(conn).await {
        Ok(view) => view,
        Err(_) => catalog.view().await,
    };
    let mut result = Inventory {
        incomplete: view.stale,
        ..Default::default()
    };
    for (agent, installed, channel, pin) in installed {
        let platform =
            view.snapshot.platforms.iter().find(|p| {
                p.registry_id == registry::registry_id_for(agent) && p.channel == channel
            });
        if platform.is_some_and(|p| p.status == "disabled") {
            continue;
        }
        let pending = version_center::pending_agent_activation_version(agent).await?;
        let recommended = platform
            .filter(|p| p.status == "active" && !view.stale)
            .map(|p| p.recommended_version.clone())
            .unwrap_or_default();
        let id = agent_id(agent)?;
        let target = Target {
            kind: Kind::Agent,
            id,
            installed,
            version: pending.clone().unwrap_or(recommended),
        };
        let status = status_for(&target, pending.is_some(), pin.is_some());
        let mut row = Item::new(target, String::new(), status);
        if status == "available" {
            check_offer(conn, agent, &mut row).await;
            result.incomplete |= row.status == "unknown";
        }
        result.items.push(row);
    }
    Ok(result)
}

fn agent_id(agent: AgentType) -> Result<String, AppCommandError> {
    serde_json::to_value(agent)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .ok_or_else(stale)
}

fn status_for(target: &Target, pending: bool, pinned: bool) -> &'static str {
    if pending {
        return "pending";
    }
    if pinned {
        return "pinned";
    }
    if target.version.is_empty() {
        return "unavailable";
    }
    if newer(&target.installed, &target.version) {
        "available"
    } else {
        "current"
    }
}

async fn check_offer(conn: &DatabaseConnection, agent: AgentType, row: &mut Item) {
    match resolve(conn, agent, &row.target).await {
        Ok(offer) => row.can_download = offer.delivery.artifact_id.is_some(),
        Err(error) => {
            tracing::warn!(code = ?error.code, "[update-center] agent offer unavailable");
            row.status = "unknown";
        }
    }
}

async fn resolve(
    conn: &DatabaseConnection,
    agent: AgentType,
    target: &Target,
) -> Result<version_center::AgentOffer, AppCommandError> {
    crate::internal_xinghe_worker::require_external_agent(agent).map_err(|_| stale())?;
    let setting = agent_setting_service::get_by_agent_type(conn, agent)
        .await
        .map_err(AppCommandError::from)?
        .ok_or_else(stale)?;
    if setting.pinned_version.is_some()
        || setting.installed_version.as_ref() != Some(&target.installed)
        || !newer(&target.installed, &target.version)
        || version_center::pending_agent_activation_version(agent)
            .await?
            .is_some()
    {
        return Err(stale());
    }
    let projection = version_center::platform_projection(conn, agent).await;
    if projection.access != version_center::PlatformAccess::Active
        || projection.recommended_version.as_ref() != Some(&target.version)
    {
        return Err(stale());
    }
    let offer = versions::resolve(
        conn,
        agent,
        &target.version,
        &setting.update_channel,
        "manual",
    )
    .await?;
    if offer.version != target.version
        || offer.channel != setting.update_channel
        || offer.registry_id != registry::registry_id_for(agent)
    {
        return Err(stale());
    }
    Ok(offer)
}

pub(super) async fn operate(
    host: &Host<'_>,
    target: &Target,
    prepare_only: bool,
) -> Result<String, AppCommandError> {
    let agent = serde_json::from_value(serde_json::Value::String(target.id.clone()))
        .map_err(|_| stale())?;
    if !registry::is_executable_identity(agent) {
        return Err(stale());
    }
    let offer = resolve(&host.db.conn, agent, target).await?;
    if prepare_only {
        host.manager
            .authorize_agent_install(agent)
            .await
            .map_err(|_| stale())?;
        version_center::prepare_update(&host.db.conn, &offer, &target.installed).await?;
        return Ok("downloaded".into());
    }
    let result = versions::install_agent_version_core(
        host.db,
        host.manager,
        host.emitter,
        agent,
        target.version.clone(),
    )
    .await?;
    Ok(result.activation_state)
}
