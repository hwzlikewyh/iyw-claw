use crate::{
    appearance::Colors, dialog_controls::text, knowledge_data::Folder, service::Service,
    workspace::Workspace,
};
use gpui_kit::{
    base::Button,
    component::{
        h_flex,
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
        v_flex,
    },
    prelude::FluentBuilder,
    *,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::HashSet, time::Duration};

#[path = "library_file_actions.rs"]
mod actions;
#[path = "library_file_rows.rs"]
mod file_rows;
#[path = "library_folders.rs"]
mod folders;
#[path = "library_status.rs"]
mod status;
#[path = "library_upload.rs"]
mod upload;
#[path = "library_page_view.rs"]
mod view;
const PAGE_SIZE: usize = 50;

#[derive(Deserialize)]
struct Directories {
    scope: String,
    folders: Vec<Folder>,
}
#[derive(Deserialize, Default)]
struct Files {
    list: Vec<Value>,
    total: usize,
}

struct Library {
    api: Service,
    tree: Option<Directories>,
    category: u8,
    folder: String,
    collapsed: HashSet<String>,
    folder_picker: bool,
    folder_scroll: ScrollHandle,
    width: Pixels,
    files: Files,
    page: usize,
    search: Entity<InputState>,
    request: u64,
    pending: Option<Task<()>>,
    status_poll: Option<Task<()>>,
    status_error: String,
    busy: bool,
    loading: bool,
    error: String,
    owner: WeakEntity<Workspace>,
}

impl Workspace {
    pub(crate) fn open_library(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.file_task.take();
        self.page_request.take();
        self.preview.take();
        self.status.clear();
        let owner = cx.weak_entity();
        let view = cx.new(|cx| Library::new((api, owner), w, cx));
        self.page_view = Some((
            "知识库".into(),
            crate::workspace_pages::Page::Native(view.into()),
        ));
        cx.notify();
    }
}

impl Library {
    fn new(
        (api, owner): (Service, WeakEntity<Workspace>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(w, cx).placeholder("搜索当前目录的文件名"));
        cx.subscribe(&search, |s: &mut Self, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                s.page = 1;
                s.load_files(Duration::from_millis(250), cx);
            }
        })
        .detach();
        let mut s = Self {
            api,
            owner,
            search,
            category: 0,
            tree: None,
            folder: String::new(),
            collapsed: Default::default(),
            folder_picker: false,
            folder_scroll: ScrollHandle::new(),
            width: px(0.),
            files: Default::default(),
            page: 1,
            request: 0,
            pending: None,
            status_poll: None,
            status_error: String::new(),
            busy: false,
            loading: false,
            error: String::new(),
        };
        s.load_tree(cx);
        s
    }
    fn load_tree(&mut self, cx: &mut Context<Self>) {
        self.request += 1;
        self.status_poll = None;
        self.status_error.clear();
        self.pending.take();
        self.loading = true;
        self.error.clear();
        let (category, api, request) = (self.category, self.api.clone(), self.request);
        self.pending = Some(cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Directories>(
                        "knowledge_library_folders",
                        json!({"category":category}),
                    )
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                if request != s.request {
                    return;
                }
                s.loading = false;
                match result {
                    Ok(tree) => {
                        if !tree.folders.iter().any(|f| f.contains(&s.folder)) {
                            s.folder = tree
                                .folders
                                .first()
                                .map(|f| f.folder_id.clone())
                                .unwrap_or_default();
                        }
                        s.tree = Some(tree);
                        s.page = 1;
                        s.load_files(Duration::ZERO, cx);
                    }
                    Err(e) => {
                        s.tree = None;
                        s.files = Files::default();
                        s.error = e;
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn load_files(&mut self, delay: Duration, cx: &mut Context<Self>) {
        let Some(tree) = &self.tree else { return };
        if self.folder.is_empty() {
            self.files = Files::default();
            return;
        }
        self.request += 1;
        self.status_poll = None;
        self.status_error.clear();
        self.loading = true;
        self.error.clear();
        let (request, api) = (self.request, self.api.clone());
        let input = json!({"scope":tree.scope,"category":self.category,"folderId":self.folder,
            "searchText":self.search.read(cx).value().trim(),"page":self.page});
        self.pending = Some(cx.spawn(async move |view, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Files>("knowledge_library_files", json!({"input":input}))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                if request != s.request {
                    return;
                }
                s.loading = false;
                match result {
                    Ok(files) => {
                        s.files = files;
                        s.poll_processing(cx);
                    }
                    Err(e) => {
                        s.files = Files::default();
                        s.error = e;
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn select_folder(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        self.folder = id;
        self.page = 1;
        self.folder_picker = false;
        self.files = Files::default();
        self.search.update(cx, |i, cx| i.set_value("", w, cx));
        self.load_files(Duration::ZERO, cx);
    }
}
fn field<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or("")
}
fn close_control(id: &'static str, label: &'static str, cx: &App) -> Button {
    let c = Colors::get(cx);
    let glyph = crate::sidebar_controls::icon(include_bytes!("../assets/dialog/X.svg"), 16.);
    c.button(id, label, glyph)
        .absolute().right_4().top_4().size_8().rounded_full()
        .text_color(c.foreground)
        .hover(move |v| v.bg(c.muted).text_color(c.danger()))
        .focus_visible(move |v| v.bg(c.muted).text_color(c.danger()))
}

fn button(id: impl Into<ElementId>, name: &str, cx: &App) -> Button {
    let c = Colors::get(cx);
    Button::new(id)
        .accessibility_label(name.to_owned())
        .h(px(32.))
        .px_2()
        .min_w_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .text_sm()
        .hover(move |s| s.bg(c.muted))
        .child(text(name.to_owned()))
}
