use crate::{
    appearance::Colors,
    dialog_controls::{text, Metrics},
    motion::DialogLayout,
    native_dialog::NativeDialog,
    service::{Conversation, Project, Service},
    workspace::Workspace,
};
use gpui_kit::{
    component::{
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    *,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Duration,
};

#[path = "manager_batch.rs"]
mod batch;
#[path = "manager_columns.rs"]
mod columns;
#[path = "manager_controls.rs"]
mod controls;
#[path = "manager_labels.rs"]
mod labels;
#[path = "manager_table.rs"]
mod table;
#[path = "manager_view.rs"]
mod view;
const FILTER_DELAY: Duration = Duration::from_millis(250);
const PAGE_SIZE: usize = 100;
const QUERY_HINT: &str = "按标题搜索…";
pub(crate) fn builtin_name(key: &str) -> Option<&'static str> {
    labels::AGENTS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, name)| *name)
}

#[derive(Clone, Deserialize)]
struct Row {
    #[serde(flatten)]
    chat: Conversation,
    pinned_at: Option<String>,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    updated_at: String,
}
#[derive(Clone, Deserialize)]
struct Folder {
    #[serde(flatten)]
    project: Project,
    parent_id: Option<i32>,
    #[serde(default)]
    kind: String,
}
#[derive(Deserialize)]
struct Page {
    items: Vec<Row>,
    next_cursor: Option<Value>,
    #[serde(default)]
    incomplete: bool,
}
struct Manager {
    api: Service,
    owner: WeakEntity<Workspace>,
    modal: Option<WeakEntity<NativeDialog>>,
    input: Entity<InputState>,
    folders: Vec<Folder>,
    scope: Option<Project>,
    agents: Vec<(String, String)>,
    project: Option<i32>,
    agent: Option<String>,
    status: Option<String>,
    selected: HashSet<i32>,
    rows: Vec<Row>,
    cursor: Option<Value>,
    incomplete: bool,
    widths: [f32; 6],
    widths_valid: bool,
    query: Option<Task<()>>,
    pending: bool,
    error: Option<String>,
    notice: Option<String>,
    catalog_error: Option<String>,
    scroll: UniformListScrollHandle,
}

impl Workspace {
    pub(super) fn session_manager(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.manage_sessions_in(None, w, cx);
    }
    pub(super) fn manage_sessions_in(
        &mut self,
        scope: Option<Project>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog_count != 0 {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let owner = cx.weak_entity();
        let agents = self
            .agents
            .iter()
            .map(|a| (a.agent_type.clone(), a.name.clone()))
            .collect();
        let input = cx.new(|cx| InputState::new(w, cx).placeholder(QUERY_HINT));
        let manager = cx.new(|cx| Manager::new((api, owner, agents), input.clone(), cx));
        let body = manager.clone();
        let guard = manager.downgrade();
        let modal = self.open_native_dialog(
            (
                DialogLayout::Manager,
                "会话管理器",
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(move |cx| guard.upgrade().is_none_or(|m| !m.read(cx).pending)),
            ),
            w,
            cx,
        );
        manager.update(cx, |s, cx| {
            s.modal = Some(modal.downgrade());
            s.project = scope.as_ref().map(|p| p.id);
            s.scope = scope;
            s.catalog(cx);
            if s.scope.is_none() {
                s.load(false, cx);
            }
        });
        input.update(cx, |f, cx| f.focus(w, cx));
    }
}

impl Manager {
    fn new(
        start: (Service, WeakEntity<Workspace>, Vec<(String, String)>),
        input: Entity<InputState>,
        cx: &mut Context<Self>,
    ) -> Self {
        let (api, owner, agents) = start;
        cx.subscribe(&input, |s, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                s.filter_changed(cx)
            }
        })
        .detach();
        cx.spawn(async move |weak, cx| loop {
            cx.background_executor()
                .timer(Duration::from_secs(60))
                .await;
            if weak.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        })
        .detach();
        Self {
            api,
            owner,
            agents,
            input,
            folders: vec![],
            scope: None,
            modal: None,
            project: None,
            agent: None,
            status: None,
            selected: HashSet::new(),
            rows: vec![],
            cursor: None,
            incomplete: false,
            widths: [0.; 6],
            widths_valid: false,
            query: None,
            pending: false,
            error: None,
            notice: None,
            catalog_error: None,
            scroll: UniformListScrollHandle::new(),
        }
    }
    fn catalog(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let folders = cx
                .background_executor()
                .spawn(async move { api.call("list_all_folder_details", json!({})) })
                .await;
            let _ = view.update(cx, |s, cx| {
                match folders {
                    Ok(rows) => {
                        s.folders = rows;
                        s.widths_valid = false;
                        s.catalog_error = None;
                        if s.scope.is_some() {
                            s.load(false, cx);
                        }
                    }
                    Err(err) => s.catalog_error = Some(err),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn filter_changed(&mut self, cx: &mut Context<Self>) {
        self.selected.clear();
        self.notice = None;
        self.load(false, cx);
    }
    fn load(&mut self, append: bool, cx: &mut Context<Self>) {
        if append && (self.query.is_some() || self.cursor.is_none()) {
            return;
        }
        self.query.take();
        self.widths_valid = false;
        if !append {
            self.rows.clear();
            self.cursor = None;
            self.incomplete = false;
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        self.error = None;
        let folders = self.project.map(|root| {
            std::iter::once(root)
                .chain(
                    self.folders
                        .iter()
                        .filter(|f| f.parent_id == Some(root))
                        .map(|f| f.project.id),
                )
                .collect::<Vec<_>>()
        });
        let search = self.input.read(cx).value();
        let params = json!({"params":{"folderIds":folders,"search":(!search.trim().is_empty()).then_some(search.trim()),
            "agentType":self.agent,"status":self.status,"sortBy":"newest","pageSize":PAGE_SIZE,"cursor":self.cursor}});
        let api = self.api.clone();
        self.query = Some(cx.spawn(async move |view, cx| {
            if !append {
                cx.background_executor().timer(FILTER_DELAY).await;
            }
            let page = cx
                .background_executor()
                .spawn(async move { api.call::<Page>("list_conversations_page", params) })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.query = None;
                match page {
                    Ok(page) => s.apply_page(page, append),
                    Err(err) => s.error = Some(err),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn apply_page(&mut self, page: Page, append: bool) {
        let mut positions: HashMap<_, _> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| (r.chat.id, i))
            .collect();
        for row in page.items {
            if let Some(i) = positions.get(&row.chat.id) {
                self.rows[*i] = row;
            } else {
                positions.insert(row.chat.id, self.rows.len());
                self.rows.push(row);
            }
        }
        if !append && page.next_cursor.is_none() {
            self.selected.retain(|id| positions.contains_key(id));
        }
        self.widths_valid = false;
        self.cursor = page.next_cursor;
        self.incomplete = page.incomplete;
    }
}
#[path = "manager_navigation.rs"]
mod navigation;
