use super::super::{market_item, plugin_client_version, plugin_platforms};
use crate::app_error::AppCommandError;
use crate::commands::update_center::{newer, Item, Target};
use futures_util::{stream::FuturesUnordered, StreamExt};
use sea_orm::DatabaseConnection;
use std::time::Duration;

const PLATFORM_KEY: &str = "SkillMarketV2.install.platformUnsupported";
const DETAIL_CONCURRENCY: usize = 4;
const DETAIL_BUDGET: Duration = Duration::from_secs(2);

pub(crate) fn blocked(error: &AppCommandError) -> bool {
    error.detail.as_deref() == Some("SKILL_CLIENT_INCOMPATIBLE")
        || error.i18n_key.as_deref() == Some(PLATFORM_KEY)
}

pub(super) fn item(target: Target, slug: Option<String>, error: &AppCommandError) -> Item {
    let mut row = Item::new(target, slug.clone().unwrap_or_default(), "incompatible");
    row.slug = slug;
    row.note = if error.i18n_key.as_deref() == Some(PLATFORM_KEY) {
        Some(PLATFORM_KEY.into())
    } else {
        error.i18n_params.as_ref().and_then(|params| {
            params
                .get("minimum")
                .filter(|value| requires_upgrade(value))
                .cloned()
        })
    };
    row
}

fn requires_upgrade(minimum: &str) -> bool {
    plugin_client_version::validate(minimum).is_ok() && newer(env!("CARGO_PKG_VERSION"), minimum)
}

// 安装计划是准入依据。版本详情仅补展示信息，整批共享等待上限，不拉文件树。
pub(super) async fn annotate(conn: &DatabaseConnection, rows: &mut [Item]) {
    let work = async {
        let mut pending = FuturesUnordered::new();
        for row in rows {
            if row.status != "incompatible" {
                continue;
            }
            pending.push(annotate_item(conn, row));
            if pending.len() == DETAIL_CONCURRENCY {
                pending.next().await;
            }
        }
        while pending.next().await.is_some() {}
    };
    if tokio::time::timeout(DETAIL_BUDGET, work).await.is_err() {
        tracing::debug!("[update-center] market compatibility details timed out");
    }
}

async fn annotate_item(conn: &DatabaseConnection, row: &mut Item) {
    let body = serde_json::json!({ "id": row.target.id, "version": row.target.version });
    let Ok(skill) = market_item(conn, &body).await else {
        return;
    };
    let version = skill.current_version;
    if skill.id != row.target.id
        || version.version != row.target.version
        || version.status != "ready"
    {
        return;
    }
    if !skill.display_name.trim().is_empty() {
        row.name = skill.display_name;
    }
    let Some(plugin) = version.plugin else {
        return;
    };
    if plugin.version != row.target.version
        || plugin_platforms::normalized(&plugin.platforms).is_err()
    {
        return;
    }
    if !plugin_platforms::supported_current(&plugin.platforms) {
        row.note = Some(PLATFORM_KEY.into());
    } else if row.note.is_none() && requires_upgrade(&plugin.min_client_version) {
        row.note = Some(plugin.min_client_version);
    }
}
