use crate::{
    motion::DialogLayout, project_dialog::ProjectForm, service::Service, workspace::Workspace,
};
use gpui_kit::component::{
    h_flex,
    input::{InputEvent, InputState},
    v_flex, ActiveTheme, Icon,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    name: String,
    path: String,
    has_children: bool,
}
enum Intent {
    Root,
    Expand,
    Select,
}
pub struct DirectoryBrowser {
    api: Service,
    form: WeakEntity<ProjectForm>,
    path: Entity<InputState>,
    root: String,
    tree: HashMap<String, Vec<Entry>>,
    expanded: HashSet<String>,
    loading: HashSet<String>,
    navigation: u64,
    selection: u64,
    error: bool,
    confirming: bool,
    active: bool,
    scale: std::rc::Rc<std::cell::Cell<f32>>,
    modal: Option<WeakEntity<crate::native_dialog::NativeDialog>>,
}

impl Workspace {
    pub fn browse_project_parent(
        &mut self,
        form: WeakEntity<ProjectForm>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(api) = self.api.clone() else { return };
        let start = form
            .upgrade()
            .and_then(|f| f.read(cx).parent.clone())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let path = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("输入目录路径...")
                .default_value(start.clone())
        });
        let browser = cx.new(|cx| {
            cx.subscribe_in(
                &path,
                window,
                |s: &mut DirectoryBrowser, input, event, w, cx| match event {
                    InputEvent::PressEnter { .. } => {
                        let p = input.read(cx).value().trim().to_owned();
                        if !p.is_empty() {
                            s.load(p, Intent::Root, w, cx);
                        }
                    }
                    InputEvent::Change => {
                        cx.notify();
                    }
                    _ => {}
                },
            )
            .detach();
            DirectoryBrowser {
                api,
                form,
                path: path.clone(),
                root: String::new(),
                tree: HashMap::new(),
                expanded: HashSet::new(),
                loading: HashSet::new(),
                navigation: 0,
                selection: 0,
                error: false,
                confirming: false,
                active: true,
                modal: None,
                scale: std::rc::Rc::new(std::cell::Cell::new(1.)),
            }
        });
        browser.update(cx, |s, cx| s.load(start, Intent::Root, window, cx));
        let content = browser.clone();
        let modal = self.open_native_dialog(
            (
                DialogLayout::Directory,
                "浏览目录",
                std::rc::Rc::new(move |_, _| content.clone().into_any_element()),
                std::rc::Rc::new(|_| true),
            ),
            window,
            cx,
        );
        let scale = modal.read(cx).scale.clone();
        browser.update(cx, |s, _| {
            s.modal = Some(modal.downgrade());
            s.scale = scale;
        });
    }
}

impl DirectoryBrowser {
    fn close(&mut self, window: &mut Window, cx: &mut App) {
        self.active = false;
        if let Some(modal) = &self.modal {
            crate::native_dialog::NativeDialog::dismiss(modal, window, cx);
        }
    }

    fn load(&mut self, path: String, intent: Intent, w: &mut Window, cx: &mut Context<Self>) {
        let nav = match intent {
            Intent::Root => {
                self.navigation += 1;
                self.selection += 1;
                self.confirming = false;
                self.navigation
            }
            _ => self.navigation,
        };
        if matches!(intent, Intent::Select) {
            self.confirming = true;
            self.selection += 1;
        }
        let selection = self.selection;
        if self.tree.contains_key(&path) {
            self.confirming = false;
            self.error = false;
            self.accept(path, intent, w, cx);
            return;
        }
        self.loading.insert(path.clone());
        self.error = false;
        cx.notify();
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let requested = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let dir = if requested.is_empty() {
                        api.call("get_home_directory", json!({}))?
                    } else {
                        requested
                    };
                    let entries =
                        api.call::<Vec<Entry>>("list_directory_entries", json!({"path":dir}))?;
                    Ok::<_, String>((dir, entries))
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.loading.remove(&path);
                if !s.active
                    || nav != s.navigation
                    || s.modal
                        .as_ref()
                        .and_then(|m| m.upgrade())
                        .is_some_and(|m| m.read(cx).is_closing())
                {
                    cx.notify();
                    return;
                }
                if matches!(intent, Intent::Select) {
                    if selection != s.selection {
                        return;
                    }
                    s.confirming = false;
                    if s.path.read(cx).value().trim() != path {
                        cx.notify();
                        return;
                    }
                }
                match result {
                    Ok((dir, entries)) => {
                        s.tree.insert(dir.clone(), entries);
                        s.accept(dir, intent, w, cx);
                    }
                    Err(_) => s.error = true,
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn accept(&mut self, dir: String, intent: Intent, w: &mut Window, cx: &mut Context<Self>) {
        match intent {
            Intent::Root => {
                self.root = dir.clone();
                self.expanded.clear();
                self.set_path(dir, w, cx);
            }
            Intent::Expand => {}
            Intent::Select => {
                self.active = false;
                let _ = self.form.update(cx, |form, cx| {
                    form.parent = Some(PathBuf::from(dir));
                    cx.notify();
                });
                self.close(w, cx);
            }
        }
        cx.notify();
    }
    fn set_path(&mut self, path: String, w: &mut Window, cx: &mut Context<Self>) {
        self.path.update(cx, |s, cx| s.set_value(path, w, cx));
        cx.notify();
    }
    fn toggle(&mut self, dir: String, w: &mut Window, cx: &mut Context<Self>) {
        if self.expanded.remove(&dir) {
            cx.notify();
            return;
        }
        self.expanded.insert(dir.clone());
        if !self.loading.contains(&dir) {
            self.load(dir, Intent::Expand, w, cx)
        }
        cx.notify();
    }
    fn up(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let value = self.path.read(cx).value();
        let input = value.trim();
        let here = if input.is_empty() {
            self.root.as_str()
        } else {
            input
        };
        if let Some(p) = Path::new(here)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            self.load(p.to_string_lossy().into_owned(), Intent::Root, w, cx);
        }
    }
}

#[path = "directory_browser_view.rs"]
mod view;
