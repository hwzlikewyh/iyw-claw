use crate::{
    service::{Conversation, Project},
    workspace::Workspace,
};
use gpui_kit::{component::input::InputContent, *};
use std::collections::HashMap;

const DEFAULT_TAB_LIMIT: usize = 8;
pub(super) type TabId = Option<i32>;

pub(crate) struct Tabs {
    pub order: Vec<TabId>,
    pub contexts: HashMap<i32, (Project, Conversation)>,
    pub failures: HashMap<TabId, crate::chat_failure::ChatFailure>,
    pub draft: Option<DraftTab>,
    pub scroll: ScrollHandle,
}
#[derive(Clone)]
pub(crate) struct DraftTab {
    pub input: InputContent,
    project: Option<Project>,
    independent: bool,
    agent: String,
}
impl Default for Tabs {
    fn default() -> Self {
        Self {
            order: vec![None],
            contexts: HashMap::new(),
            failures: HashMap::new(),
            draft: None,
            scroll: ScrollHandle::new(),
        }
    }
}
gpui_kit::actions!(conversation_tabs, [NextTab, PreviousTab, CloseTab]);

impl Workspace {
    pub(super) fn tab_id(&self) -> TabId {
        self.selected.as_ref().map(|s| s.id)
    }
    pub(crate) fn register_tab(&mut self, id: TabId, cx: &mut Context<Self>) -> bool {
        if self.tabs.order.contains(&id) {
            return true;
        }
        if self.tabs.order.len() >= DEFAULT_TAB_LIMIT {
            self.status = format!("已达到 {DEFAULT_TAB_LIMIT} 个会话标签上限，请先关闭标签。");
            cx.notify();
            return false;
        }
        self.tabs.order.push(id);
        true
    }
    pub(crate) fn stash_draft_tab(&mut self, cx: &App) {
        if self.selected.is_none() && self.tabs.order.contains(&None) {
            self.tabs.draft = Some(DraftTab {
                input: self.draft.read(cx).content(),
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
                self.show_sidebar_session(folder, session, w, cx);
            }
        } else {
            self.restore_draft(w, cx);
        }
        self.reveal_tab(cx);
    }
    pub(crate) fn reveal_tab(&self, _: &App) {
        if let Some(index) = self.tabs.order.iter().position(|id| *id == self.tab_id()) {
            self.tabs.scroll.scroll_to_item(index);
        }
    }
    pub(crate) fn restore_draft(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.clear_selection(w, cx);
        if let Some(tab) = self.tabs.draft.take() {
            self.project = tab.project;
            self.home.independent = tab.independent;
            self.agent = tab.agent;
            self.draft.update(cx, |s, cx| s.set_value(tab.input, w, cx));
        }
        self.failure = self.tabs.failures.remove(&None).unwrap_or_default();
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
        if self.busy || self.pending {
            return;
        }
        let Some(index) = self.tabs.order.iter().position(|row| *row == id) else {
            return;
        };
        self.tabs.order.remove(index);
        self.tabs.failures.remove(&id);
        if let Some(chat) = id {
            self.tasks.forget(chat);
            if let Some(api) = &self.api { api.forget_connection(chat); }
            self.tabs.contexts.remove(&chat);
            self.drafts.remove(&chat);
        } else {
            self.tabs.draft = None;
        }
        if self.tab_id() == id {
            if self.tabs.order.is_empty() {
                self.clear_selection(w, cx);
                self.tabs.order.push(None);
                self.home.independent = true;
            } else {
                let next = self.tabs.order[index.min(self.tabs.order.len() - 1)];
                self.switch_tab(next, w, cx);
            }
        }
        self.retain_attachment_payloads(cx);
        cx.notify();
    }
}
