use crate::{
    service::{Conversation, Project},
    workspace::Workspace,
};
use gpui_kit::{component::input::InputContent, *};
use std::{cell::Cell, collections::HashMap, rc::Rc};

pub(super) type TabId = Option<i32>;

struct DraftPosition {
    selection: std::ops::Range<usize>,
    reversed: bool,
    scroll: Point<Pixels>,
}

pub(crate) struct Tabs {
    pub order: Vec<TabId>,
    pub(crate) recent: crate::transcript::Recent,
    pub contexts: HashMap<i32, (Project, Conversation)>,
    pub failures: HashMap<TabId, crate::chat_failure::ChatFailure>,
    pub completions: HashMap<i32, Vec<crate::turn_completion::Completion>>,
    event_cursors: HashMap<i32, (String, Rc<Cell<Option<u64>>>)>,
    positions: HashMap<TabId, DraftPosition>,
    pub draft: Option<DraftTab>,
    pub scroll: ScrollHandle,
}
#[derive(Clone)]
pub(crate) struct DraftTab {
    pub input: InputContent,
    pub(crate) project: Option<Project>,
    pub(crate) independent: bool,
    pub(crate) agent: String,
}
impl Default for Tabs {
    fn default() -> Self {
        Self {
            order: vec![None],
            recent: Default::default(),
            contexts: HashMap::new(),
            failures: HashMap::new(),
            completions: HashMap::new(),
            event_cursors: HashMap::new(),
            positions: HashMap::new(),
            draft: None,
            scroll: ScrollHandle::new(),
        }
    }
}
gpui_kit::actions!(conversation_tabs, [NextTab, PreviousTab, CloseTab]);

impl Tabs {
    pub(crate) fn forget_position(&mut self, id: TabId) {
        self.positions.remove(&id);
    }

    pub(crate) fn observed_connections(&self) -> impl Iterator<Item=(i32,&str)> {
        self.event_cursors.iter().map(|(chat,(connection,_))|(*chat,connection.as_str()))
    }
    pub(crate) fn event_cursor(&mut self, chat: i32, connection: &str) -> Rc<Cell<Option<u64>>> {
        let entry = self.event_cursors.entry(chat).or_default();
        if entry.0 != connection {
            *entry = (connection.to_owned(), Rc::default());
        }
        entry.1.clone()
    }
}

impl Workspace {
    pub(super) fn tab_id(&self) -> TabId {
        self.selected.as_ref().map(|s| s.id)
    }
    pub(crate) fn register_tab(&mut self, id: TabId, cx: &mut Context<Self>) -> bool {
        if self.tabs.order.contains(&id) {
            return true;
        }
        let limit = crate::workspace_settings::preferences::Preferences::current(cx).tab_limit;
        if limit > 0 && self.tabs.order.len() >= limit {
            self.status = format!("已达到 {limit} 个会话标签上限，请先关闭标签，或在设置中调整。");
            cx.notify();
            return false;
        }
        self.tabs.order.push(id);
        true
    }
    pub(crate) fn stash_draft_tab(&mut self, cx: &App) {
        let id = self.tab_id();
        if !self.tabs.order.contains(&id) {
            return;
        }
        let input = self.draft.read(cx);
        if input.text().len() > 0 {
            self.tabs.positions.insert(id, DraftPosition {
                selection: input.selected_range(),
                reversed: input.is_selection_reversed(),
                scroll: input.scroll_offset(),
            });
        } else {
            self.tabs.forget_position(id);
        }
        if id.is_none() {
            self.tabs.draft = Some(DraftTab {
                input: input.content(),
                project: self.project.clone(),
                independent: self.home.independent,
                agent: self.agent.clone(),
            });
        }
    }
    pub(crate) fn bind_tab(&mut self, project: &Project, item: &Conversation) {
        if self.selected.is_none() {
            if let Some(tab) = self.tabs.order.iter_mut().find(|id| id.is_none()) {
                *tab = Some(item.id);
            }
            self.tabs.draft = None;
            self.tabs.forget_position(None);
        }
        self.tabs
            .contexts
            .insert(item.id, (project.clone(), item.clone()));
    }
    pub(super) fn switch_tab(&mut self, id: TabId, w: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_count > 0 || self.busy || self.pending {
            return;
        }
        self.page_request.take();
        self.page_view.take();
        if id == self.tab_id() {
            cx.notify();
            return;
        }
        if let Some(id) = id {
            if let Some((folder, session)) = self.tabs.contexts.get(&id).cloned() {
                let session = self.sessions.iter()
                    .find(|item| item.id == id && item.folder_id == folder.id)
                    .cloned()
                    .unwrap_or(session);
                self.show_sidebar_session(folder, session, w, cx);
            }
        } else {
            self.restore_draft(w, cx);
            self.reveal_tab(cx);
        }
    }
    pub(crate) fn reveal_tab(&self, _: &App) {
        if let Some(index) = self.tabs.order.iter().position(|id| *id == self.tab_id()) {
            self.tabs.scroll.scroll_to_item(index);
        }
    }
    // Textarea 的 set_value 不发 Change。清空、恢复和插入场景时同步按钮与侧问状态。
    pub(crate) fn set_draft_content(
        &mut self,
        content: impl Into<InputContent>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let content = content.into();
        self.can_send_draft = crate::composer_plugin::has_input(&content);
        self.side.command = crate::side_question::parse(crate::side_question::command_text(&content)).is_some();
        self.draft.update(cx, |draft, cx| draft.set_value(content, w, cx));
        cx.notify();
    }

    pub(crate) fn restore_draft(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.restore_draft_in(None, w, cx);
    }

    pub(crate) fn restore_tab_input(
        &mut self,
        (id, content): (TabId, InputContent),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_draft_content(content, w, cx);
        if let Some(position) = self.tabs.positions.remove(&id) {
            let resume = self.dialog_count == 0 && self.page_view.is_none();
            self.draft.update(cx, |field, cx| {
                field.set_selected_range_with_direction(position.selection, position.reversed, cx);
                field.set_scroll_offset(position.scroll, cx);
                if resume && field.is_editable() && !field.focus_handle(cx).is_focused(w) {
                    field.focus(w, cx);
                }
            });
        }
    }

    pub(crate) fn restore_draft_in(
        &mut self,
        target: Option<(Option<Project>, String)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_selection(w, cx);
        if let Some(tab) = self.tabs.draft.take() {
            self.project = tab.project;
            self.home.independent = tab.independent;
            self.agent = tab.agent;
            self.restore_tab_input((None, tab.input), w, cx);
        }
        self.failure = self.tabs.failures.remove(&None).unwrap_or_default();
        if let Some((project, agent)) = target {
            let current = self.project.as_ref().filter(|_| !self.home.independent);
            let same_directory = match (current, project.as_ref()) {
                (Some(old), Some(new)) => old.id == new.id && old.path == new.path,
                (None, None) => true,
                _ => false,
            };
            if !same_directory || self.agent != agent {
                self.failure = Default::default();
                self.retain_attachment_payloads(cx);
            }
            self.home.independent = project.is_none();
            self.project = project;
            self.agent = agent;
        }
        self.load_models(false, cx);
        cx.notify();
    }
    pub(super) fn cycle_tab(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        let count = self.tabs.order.len();
        if count < 2 {
            return;
        }
        let i = self
            .tabs
            .order
            .iter()
            .position(|id| *id == self.tab_id())
            .unwrap_or_default();
        let next = if forward {
            (i + 1) % count
        } else {
            (i + count - 1) % count
        };
        self.switch_tab(self.tabs.order[next], w, cx);
    }
    pub(crate) fn close_tab(&mut self, id: TabId, w: &mut Window, cx: &mut Context<Self>) {
        self.remove_tab((id,false),w,cx);
    }
    pub(crate) fn close_moved_tab(&mut self, id: TabId, w: &mut Window, cx: &mut Context<Self>) {
        self.remove_tab((id,true),w,cx);
    }
    fn remove_tab(&mut self, (id,moving): (TabId,bool), w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.pending || self.uploading || self.delivery.submitting(id) {
            return;
        }
        let Some(index) = self.tabs.order.iter().position(|row| *row == id) else {
            return;
        };
        self.tabs.order.remove(index);
        self.tabs.forget_position(id);
        self.tabs.failures.remove(&id);
        if let Some(chat) = id {
            self.tasks.forget(chat);
            if !moving {if let Some(api) = &self.api { api.forget_connection(chat); }}
            self.tabs.recent.forget(chat);
            self.tabs.contexts.remove(&chat);
            self.tabs.completions.remove(&chat);
            self.tabs.event_cursors.remove(&chat);
            self.delivery.close(chat);
            self.drafts.remove(&chat);
        } else {
            self.tabs.draft = None;
        }
        if self.tab_id() == id {
            if self.tabs.order.is_empty() {
                self.clear_selection(w, cx);
                if moving || !self.collapse_empty_pane(w, cx) {
                    self.tabs.order.push(None);
                    self.home.independent = true;
                }
            } else {
                let next = self.tabs.order[index.min(self.tabs.order.len() - 1)];
                self.switch_tab(next, w, cx);
            }
        }
        self.retain_attachment_payloads(cx);
        cx.notify();
    }
}
