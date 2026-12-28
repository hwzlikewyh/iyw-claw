use crate::{
    service::{Conversation, Project},
    workspace::Workspace,
};
use gpui_kit::*;
use serde_json::json;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Section {
    Pinned,
    Bots,
    Projects,
    Chats,
}
impl Section {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Bots => "Bot 群聊",
            Self::Pinned => "已置顶",
            Self::Projects => "项目",
            Self::Chats => "独立对话",
        }
    }
}
#[derive(Clone, Copy)]
pub(super) enum Row {
    Section(Section),
    BotActions,
    BotGroup(usize),
    BotTopic(usize, usize),
    Project(usize, usize),
    Conversation(usize),
    Empty(&'static str),
}
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct ViewOptions {
    pub show_completed: bool,
    pub created_first: bool,
    pub chats_first: bool,
}
#[derive(Default)]
pub(crate) struct SidebarTree {
    pub options: ViewOptions,
    pub(crate) filters: crate::sidebar_filter::Filters,
    pub(super) rows: Vec<Row>,
    pub(super) folded: HashSet<Section>,
    pub(super) closed_projects: HashSet<i32>,
    pub(super) scroll: UniformListScrollHandle,
    pub revision: u64,
    pub changes: crate::workspace::SidebarChanges,
    open_request: u64,
}

impl Workspace {
    pub(crate) fn rebuild_tree(&mut self) {
        let mut pinned = Vec::new();
        let mut chats = Vec::new();
        let mut projects: HashMap<i32, Vec<usize>> = HashMap::new();
        let cutoff = self.tree.filters.cutoff();
        for (index, chat) in self.sessions.iter().enumerate() {
            if !self.tree.filters.includes(chat, cutoff) {
                continue;
            }
            if chat.pinned_at.is_some() {
                pinned.push(index);
            } else if !self.tree.options.show_completed && !self.tree.filters.has_status()
                && chat.status == "completed"
            {
                continue;
            } else if chat.kind == "chat" {
                chats.push(index);
            } else {
                projects.entry(chat.folder_id).or_default().push(index);
            }
        }
        pinned.sort_by(|a, b| {
            self.sessions[*b]
                .pinned_at
                .cmp(&self.sessions[*a].pinned_at)
        });
        for entries in projects.values_mut() {
            entries.sort_by(|a, b| {
                let key = |i: usize| {
                    if self.tree.options.created_first {
                        &self.sessions[i].created_at
                    } else {
                        &self.sessions[i].updated_at
                    }
                };
                key(*b)
                    .cmp(key(*a))
                    .then_with(|| self.sessions[*b].id.cmp(&self.sessions[*a].id))
            });
        }
        chats.sort_by(|a, b| {
            self.sessions[*b]
                .updated_at
                .cmp(&self.sessions[*a].updated_at)
        });
        let mut rows = Vec::new();
        if !pinned.is_empty() {
            self.tree
                .append_section(&mut rows, Section::Pinned, &pinned);
        }
        rows.push(Row::Section(Section::Bots));
        if !self.tree.folded.contains(&Section::Bots) { self.bots.sidebar_rows(&mut rows); }
        if self.tree.options.chats_first {
            self.tree.append_section(&mut rows, Section::Chats, &chats);
        }
        if !self.projects.is_empty() {
            rows.push(Row::Section(Section::Projects));
            if !self.tree.folded.contains(&Section::Projects) {
                for (i, project) in self.projects.iter().enumerate() {
                    let entries = projects
                        .get(&project.id)
                        .map(Vec::as_slice)
                        .unwrap_or_default();
                    rows.push(Row::Project(i, entries.len()));
                    if self.tree.closed_projects.contains(&project.id) {
                        continue;
                    }
                    rows.extend(entries.iter().copied().map(Row::Conversation));
                    if entries.is_empty() {
                        rows.push(Row::Empty(self.tree.filters.empty_text("暂无会话")));
                    }
                }
            }
        }
        if !self.tree.options.chats_first {
            self.tree.append_section(&mut rows, Section::Chats, &chats);
        }
        self.tree.rows = rows;
    }
    pub(super) fn open_sidebar_session(
        &mut self,
        session: Conversation,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending || self.busy {
            return;
        }
        self.tree.open_request += 1;
        let request = self.tree.open_request;
        if let Some(project) = self
            .projects
            .iter()
            .find(|p| p.id == session.folder_id)
            .cloned()
        {
            self.show_sidebar_session(project, session, w, cx);
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let epoch = self.epoch;
        cx.spawn_in(w, async move |owner, cx| {
            let id = session.folder_id;
            let command = if session.kind == "chat" {
                "get_folder"
            } else {
                "open_folder_by_id"
            };
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Project>(command, json!({"folderId":id})) })
                .await;
            let _ = owner.update_in(cx, |s, w, cx| {
                if s.tree.open_request != request || s.epoch != epoch || s.pending || s.busy {
                    return;
                }
                match result {
                    Ok(project) => s.show_sidebar_session(project, session, w, cx),
                    Err(error) => {
                        s.status = error;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }
    pub(crate) fn show_sidebar_session(
        &mut self,
        project: Project,
        session: Conversation,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.register_tab(Some(session.id), cx) {
            return;
        }
        self.close_sidebar_drawer(w, cx);
        self.page_request.take();
        self.page_view.take();
        if self.active(session.id) {
            cx.notify();
            return;
        }
        self.tabs
            .contexts
            .insert(session.id, (project.clone(), session.clone()));
        let added_project = session.kind != "chat" && !self.projects.iter().any(|p| p.id == project.id);
        if added_project {
            self.projects.push(project.clone());
        }
        self.select((project, session), w, cx);
        self.reveal_tab(cx);
        // 选中态由可见行即时读取，切换已有会话无需重新分组和排序整个侧栏。
        if added_project || self.tree.filters.cutoff().is_some() {
            self.rebuild_tree();
        }
    }
    pub(super) fn locate_session(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.reset_sidebar_filters(cx);
        if self.selected.as_ref().is_some_and(|s| s.status == "completed") && !self.tree.options.show_completed {
            self.set_show_completed(true, w, cx);
        }
        if let Some(topic) = self.displayed_topic() {
            self.locate_bot_topic(topic, cx);
            return;
        }
        let Some(selected) = &self.selected else {
            return;
        };
        let id = selected.id;
        let current = self
            .sessions
            .iter()
            .find(|s| s.id == id)
            .unwrap_or(selected);
        let group = if current.pinned_at.is_some() {
            Section::Pinned
        } else if current.kind == "chat" {
            Section::Chats
        } else {
            Section::Projects
        };
        self.tree.folded.remove(&group);
        self.tree.closed_projects.remove(&selected.folder_id);
        self.rebuild_tree();
        if let Some(index) = self
            .tree
            .rows
            .iter()
            .position(|r| matches!(r,Row::Conversation(i) if self.sessions[*i].id==id))
        {
            self.tree
                .scroll
                .scroll_to_item(index, ScrollStrategy::Center);
        }
        cx.notify();
    }
}
impl SidebarTree {
    fn append_section(&self, rows: &mut Vec<Row>, section: Section, items: &[usize]) {
        rows.push(Row::Section(section));
        if self.folded.contains(&section) {
            return;
        }
        rows.extend(items.iter().copied().map(Row::Conversation));
        if items.is_empty() {
            rows.push(Row::Empty(self.filters.empty_text("暂无独立对话")));
        }
    }
}
