use super::{
    market, market_commit,
    market_types::{Document, OptionSpec},
    InstallSelection,
};
use crate::app_error::AppCommandError;
use crate::commands::{
    mcp_catalog,
    update_center::{newer, stale, Inventory, Item, Kind, Target},
};
use futures_util::{stream, StreamExt};
use sea_orm::DatabaseConnection;
use serde_json::{json, Value};

const MAX_CONCURRENT: usize = 3;

fn metadata<'a>(id: &str, spec: &'a Value) -> Option<&'a Value> {
    let meta = spec.get("iyw_market")?;
    if meta["id"].as_str()? != id || meta["version"].as_str()?.is_empty() {
        return None;
    }
    Some(meta)
}

fn option<'a>(doc: &'a Document, spec: &Value) -> Option<&'a OptionSpec> {
    let installed = &spec["iyw_market"];
    let key = installed["option"].as_str()?;
    doc.install_options
        .iter()
        .find(|opt| opt.id == key && market::supported_platform(opt))
}

fn needs_configuration(spec: &Value, option: &OptionSpec) -> bool {
    let market = &spec["iyw_market"];
    !option.parameters.is_empty()
        || spec.get("iyw_secret_ref").is_some()
        || market["auth_mode"].as_str().unwrap_or_default() != option.auth_mode
        || market["agents"] != json!(option.agents)
        || option.auth_mode == "cli"
}

async fn describe(
    conn: &DatabaseConnection,
    id: &str,
    spec: &Value,
) -> Result<Option<Item>, AppCommandError> {
    let Some(meta) = metadata(id, spec) else {
        return Ok(None);
    };
    let installed = meta["version"].as_str().ok_or_else(stale)?;
    let raw = market::request(conn, "detail", json!({"id":id})).await?;
    let doc: Document = serde_json::from_value(raw).map_err(|_| stale())?;
    if doc.server_id != id || !newer(installed, &doc.latest_version) {
        return Ok(None);
    }
    let Some(option) = option(&doc, spec) else {
        return Ok(None);
    };
    let target = Target {
        kind: Kind::Connector,
        id: id.into(),
        installed: installed.into(),
        version: doc.latest_version.clone(),
    };
    let mut row = Item::new(target, doc.name.clone(), "available");
    if needs_configuration(spec, option) {
        row.status = "review";
        row.note = Some("请在连接器市场确认安装选项和账号配置，原有配置将保留至确认。".into());
    } else {
        row.can_download = !option.artifact_id.is_empty();
    }
    Ok(Some(row))
}

pub(crate) async fn inventory(conn: &DatabaseConnection) -> Result<Inventory, AppCommandError> {
    let catalog = mcp_catalog::load_or_import(conn, super::scan_legacy_server_specs).await?;
    let mut local = Vec::new();
    for (id, entry) in catalog.servers {
        if entry.sources.is_empty() && metadata(&id, &entry.spec).is_some() {
            local.push((id, entry.spec));
        }
    }
    let queries =
        stream::iter(local).map(|(id, spec)| async move { describe(conn, &id, &spec).await });
    let mut results = queries.buffered(MAX_CONCURRENT);
    let mut inventory = Inventory::default();
    while let Some(result) = results.next().await {
        match result {
            Ok(Some(row)) => inventory.items.push(row),
            Ok(None) => (),
            Err(error) => {
                inventory.incomplete = true;
                tracing::warn!(code = ?error.code, "[update-center] connector version check failed");
            }
        }
    }
    Ok(inventory)
}

async fn downloads_enabled(conn: &DatabaseConnection) -> bool {
    crate::commands::system_settings::load_skill_auto_update_settings(conn)
        .await
        .is_ok_and(|prefs| prefs.enabled || prefs.download_only)
}

pub(crate) async fn prepare_background(conn: &DatabaseConnection) {
    if !downloads_enabled(conn).await {
        return;
    }
    let Ok(result) = inventory(conn).await else {
        return;
    };
    let pending = result.items.into_iter().filter(|item| item.can_download);
    stream::iter(pending)
        .for_each_concurrent(
            crate::commands::update_center::PREFETCH_LIMIT,
            |item| async move {
                let Ok(_guard) = crate::commands::update_center::prefetch_slot().await else {
                    return;
                };
                if !downloads_enabled(conn).await {
                    return;
                }
                if let Err(error) = operate(conn, &item.target, true).await {
                    tracing::warn!(code=?error.code,"[update-center] connector preparation failed");
                }
            },
        )
        .await;
}

pub(crate) async fn operate(
    conn: &DatabaseConnection,
    target: &Target,
    prepare_only: bool,
) -> Result<String, AppCommandError> {
    super::require_private_agent_storage_for_write()?;
    let slot = market_commit::prepare(conn, &target.id).await?;
    let spec = &slot.previous.as_ref().ok_or_else(stale)?.spec;
    let current = metadata(&target.id, spec).ok_or_else(stale)?;
    if current["version"].as_str() != Some(target.installed.as_str())
        || !newer(&target.installed, &target.version)
    {
        return Err(stale());
    }
    let plan = market::request(conn, "install-plan", json!({"id":target.id})).await?;
    let doc: Document = serde_json::from_value(plan["connector"].clone()).map_err(|_| stale())?;
    let option = option(&doc, spec).ok_or_else(stale)?;
    if doc.server_id != target.id
        || doc.latest_version != target.version
        || needs_configuration(spec, option)
    {
        return Err(stale());
    }
    if prepare_only {
        if option.artifact_id.is_empty() {
            return Err(stale());
        }
        super::market_artifact::install(
            conn,
            (&doc, option, &plan["downloads"][&option.artifact_id]),
        )
        .await?;
        return Ok("downloaded".into());
    }
    let selection =
        InstallSelection::new(Some(option.id.clone()), Some(option.protocol.clone()), None)?;
    let next = super::market_install::install_plan(conn, (&target.id, &selection), &plan).await?;
    market_commit::commit(conn, (&target.id, slot, next)).await?;
    Ok("active".into())
}
