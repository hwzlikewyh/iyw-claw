use super::*;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};

const DELETED_LIMIT: usize = 512;

#[derive(Default)]
pub(crate) struct SidebarChanges {
    pub(crate) needs_refresh: bool,
    deleted_ids: VecDeque<i32>,
    loading: Option<u64>,
    upserts: HashMap<i32, Conversation>,
    statuses: HashMap<i32, String>,
}

impl SidebarChanges {
    pub(super) fn deleted(&mut self, id: i32) {
        self.upserts.remove(&id);
        self.statuses.remove(&id);
        if !self.deleted_ids.contains(&id) {
            self.deleted_ids.push_back(id);
            if self.deleted_ids.len() > DELETED_LIMIT {
                self.deleted_ids.pop_front();
            }
        }
    }

    fn start(&mut self, revision: u64) {
        self.loading = Some(revision);
        self.needs_refresh = false;
        self.upserts.clear();
        self.statuses.clear();
    }

    fn status(&mut self, id: i32, status: &str) {
        if let Some(row) = self.upserts.get_mut(&id) {
            row.status = status.into();
        } else {
            self.statuses.insert(id, status.into());
        }
    }

    // 只合并请求发出之后的变化。状态事件没有完整摘要，必须保留本次返回的其他字段。
    fn merge(&mut self, mut rows: Vec<Conversation>) -> Vec<Conversation> {
        let deleted: HashSet<_> = self.deleted_ids.iter().copied().collect();
        rows.retain(|row| !deleted.contains(&row.id));
        for row in &mut rows {
            if let Some(next) = self.upserts.remove(&row.id) {
                *row = next;
            }
            if let Some(status) = self.statuses.remove(&row.id) {
                row.status = status;
            }
        }
        rows.extend(self.upserts.drain().map(|(_, row)| row));
        self.statuses.clear();
        rows
    }
}

impl Workspace {
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.refresh_sidebar(cx);
        cx.spawn(async move |owner, cx| {
            let result = api.catalog(cx.background_executor()).await;
            let _ = owner.update(cx, |this, cx| {
                match result {
                    Ok(catalog) => this.catalog(catalog, cx),
                    Err(message) => this.status = message,
                }
                cx.notify();
            });
        }).detach();
    }

    fn catalog(&mut self, catalog: Catalog, cx: &mut Context<Self>) {
        self.projects = catalog.projects;
        self.agents = catalog.agents;
        if self.selected.is_none() && !self.agents.iter().any(|agent| agent.agent_type == self.agent) {
            self.agent = self
                .agents
                .first()
                .map(|a| a.agent_type.clone())
                .unwrap_or_default();
        }
        self.load_models(false, cx);
        if self.status == "正在加载工作区…" {
            self.status.clear();
        }
        if self.project.is_none() {
            if let Some(folder) = self.projects.first().cloned() {
                self.project = Some(folder);
            }
        }
        self.rebuild_tree();
        #[cfg(windows)]
        if !self.panes.secondary {crate::tray::refresh_recent(cx);}
    }

    pub(crate) fn refresh_sidebar(&mut self, cx: &mut Context<Self>) {
        self.tree.revision += 1;
        let revision = self.tree.revision;
        self.tree.changes.start(revision);
        self.run(
            cx,
            |api| {
                api.call::<Vec<Conversation>>(
                    "list_all_conversations",
                    json!({
                        "sortBy":"newest", "includeChildren":false
                    }),
                )
            },
            move |s, result, _| {
                if s.tree.changes.loading != Some(revision) {
                    return;
                }
                s.tree.changes.loading = None;
                if s.tree.revision != revision {
                    return;
                }
                match result {
                    Ok(rows) => {
                        s.sessions = s.tree.changes.merge(rows);
                        s.sync_open_titles(0..s.sessions.len());
                        s.rebuild_tree();
                    }
                    Err(error) => s.status = error,
                }
            },
        );
    }

    fn sync_open_titles(&mut self, updated: std::ops::Range<usize>) {
        for row in &self.sessions[updated] {
            if let Some((_, tab)) = self.tabs.contexts.get_mut(&row.id) {
                if tab.title != row.title { tab.title.clone_from(&row.title); }
            }
            if let Some(chat) = self.selected.as_mut().filter(|chat| chat.id == row.id) {
                // 历史页仍属于加载时的版本，不能用新摘要的时间戳给旧记录续期。
                if chat.title != row.title { chat.title.clone_from(&row.title); }
                if chat.external_id.is_none() && chat.agent_type == row.agent_type && chat.folder_id == row.folder_id {
                    chat.external_id.clone_from(&row.external_id);
                }
            }
        }
    }

    pub(crate) fn apply_conversation_change(&mut self, change: &Value, cx: &mut Context<Self>) {
        let changes = &mut self.tree.changes;
        let loading = changes.loading == Some(self.tree.revision);
        let id = change["id"].as_i64().and_then(|v| i32::try_from(v).ok());
        match (change["kind"].as_str(), id) {
            (Some("upsert"), _) if change["summary"]["parent_id"].is_null() => {
                let Ok(row) = Conversation::deserialize(&change["summary"]) else { return };
                if row.kind == "bot_group" || changes.deleted_ids.contains(&row.id) { return; }
                if loading {
                    changes.statuses.remove(&row.id);
                    changes.upserts.insert(row.id, row.clone());
                }
                self.tabs.recent.forget(row.id);
                let index = if let Some(index) = self.sessions.iter().position(|old| old.id == row.id) {
                    self.sessions[index] = row;
                    index
                } else {
                    self.sessions.insert(0, row);
                    0
                };
                self.sync_open_titles(index..index + 1);
            }
            (Some("status"), Some(id)) => {
                let Some(status) = change["status"].as_str() else { return };
                if loading { changes.status(id, status); }
                let Some(row) = self.sessions.iter_mut().find(|row| row.id == id) else { return };
                if row.status == status { return; }
                row.status = status.into();
                self.tabs.recent.forget(id);
            }
            (Some("deleted"), Some(id)) => {
                changes.deleted(id);
                self.tabs.recent.forget(id);
                self.sessions.retain(|row| row.id != id);
            }
            _ => return,
        }
        self.rebuild_tree();
        cx.notify();
    }
}
