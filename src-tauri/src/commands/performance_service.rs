use crate::acp::manager::ConnectionManager;
use crate::db::entities::conversation;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QuerySelect};
use std::collections::{BTreeSet, HashMap};

use super::{collect_stats, AppPerformanceStats};

pub async fn get_performance_stats_core(
    manager: &ConnectionManager,
    db: &sea_orm::DatabaseConnection,
) -> AppPerformanceStats {
    let sessions = manager.runtime_session_snapshots().await;
    #[cfg(feature = "tauri-runtime")]
    let sample = move || collect_stats(sessions, None);
    #[cfg(not(feature = "tauri-runtime"))]
    let sample = move || collect_stats(sessions);
    let mut stats = tokio::task::spawn_blocking(sample)
        .await
        .unwrap_or_default();
    hydrate_conversation_titles(db, &mut stats).await;
    stats
}

#[cfg(feature = "tauri-runtime")]
pub(super) async fn get_performance_stats_with_browser_core(
    manager: &ConnectionManager,
    db: &sea_orm::DatabaseConnection,
    managed_browser: Option<crate::browser::ManagedBrowserProcessSnapshot>,
) -> AppPerformanceStats {
    let sessions = manager.runtime_session_snapshots().await;
    let sample = move || collect_stats(sessions, managed_browser);
    let mut stats = tokio::task::spawn_blocking(sample)
        .await
        .unwrap_or_default();
    hydrate_conversation_titles(db, &mut stats).await;
    stats
}

async fn hydrate_conversation_titles(
    db: &sea_orm::DatabaseConnection,
    stats: &mut AppPerformanceStats,
) {
    const IDS_PER_QUERY: usize = 500;
    let ids: BTreeSet<_> = stats.agent_sessions.iter().filter_map(|s| s.conversation_id).collect();
    let ids: Vec<_> = ids.into_iter().collect();
    let mut titles = HashMap::new();
    for batch in ids.chunks(IDS_PER_QUERY) {
        let result = conversation::Entity::find()
            .select_only()
            .columns([conversation::Column::Id, conversation::Column::Title])
            .filter(conversation::Column::Id.is_in(batch.iter().copied()))
            .filter(conversation::Column::DeletedAt.is_null())
            .into_tuple::<(i32, Option<String>)>()
            .all(db)
            .await;
        if let Ok(rows) = result {
            titles.extend(rows);
        }
    }
    for session in &mut stats.agent_sessions {
        session.conversation_title = session.conversation_id.and_then(|id| titles.get(&id)?.clone());
    }
}
