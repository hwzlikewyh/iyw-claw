use crate::{
    appearance::Colors,
    attachment::Attachment,
    motion::DialogLayout,
    native_dialog::NativeDialog,
    service::{Project, Service},
    workspace::Workspace,
};
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{h_flex, v_flex, Icon},
    prelude::FluentBuilder,
    *,
};
use serde::Deserialize;
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
};

const TITLE: &str = "引用项目内容";
#[path = "project_reference_data.rs"]
mod data;
#[path = "project_reference_tree.rs"]
mod tree;
#[path = "project_reference_view.rs"]
mod view;
#[path = "project_reference_workspace.rs"]
mod workspace;
pub(crate) use data::{artifact_page, children, Choice, Nodes};

struct Picker {
    owner: WeakEntity<Workspace>,
    epoch: u64,
    api: Service,
    project: Option<Project>,
    modal: Option<WeakEntity<NativeDialog>>,
    scale: Rc<Cell<f32>>,
    artifacts_tab: bool,
    selection: Option<Choice>,
    artifacts: Nodes,
    tree_open: bool,
    expanded: HashSet<PathBuf>,
    directories: HashMap<PathBuf, Nodes>,
    tab_focus: [FocusHandle; 2],
    browse_focus: FocusHandle,
}

impl Workspace {
    pub(crate) fn open_project_reference(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_count > 0 {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let owner = cx.weak_entity();
        let epoch = self.epoch;
        let project = self
            .project
            .clone()
            .filter(|_| !self.home.independent || self.selected.is_some());
        let picker = cx.new(|cx| Picker {
            epoch,
            owner,
            api,
            artifacts_tab: project.is_none(),
            project,
            selection: None,
            modal: None,
            scale: Rc::new(Cell::new(1.)),
            tree_open: false,
            artifacts: Nodes::Loading,
            expanded: Default::default(),
            directories: Default::default(),
            tab_focus: [cx.focus_handle(), cx.focus_handle()],
            browse_focus: cx.focus_handle(),
        });
        let view = picker.clone();
        let focus = self.draft.read(cx).focus_handle(cx);
        let modal = self.open_native_dialog(
            (
                DialogLayout::ProjectReference,
                TITLE,
                Rc::new(move |_, _| view.clone().into_any_element()),
                Rc::new(|_| true),
            ),
            w,
            cx,
        );
        modal.update(cx, |m, _| m.return_focus_to(focus));
        picker.update(cx, |p, cx| {
            p.modal = Some(modal.downgrade());
            p.scale = modal.read(cx).scale.clone();
            p.load_artifacts(cx);
        });
        let focus = picker.read(cx).browse_focus.clone();
        w.focus(&focus, cx);
    }
}
impl Picker {
    fn dismiss(&self, w: &mut Window, cx: &mut App) {
        if let Some(modal) = &self.modal {
            NativeDialog::dismiss(modal, w, cx);
        }
    }
    fn insert(&self, choice: Choice, w: &mut Window, cx: &mut App) {
        if let Some(owner) = self.owner.upgrade() {
            owner.update(cx, |workspace, cx| {
                if workspace.epoch == self.epoch {
                    workspace.insert_attachment(&choice.attachment(), w, cx);
                }
            });
        }
        self.dismiss(w, cx);
    }
    fn browse(&self, w: &mut Window, cx: &mut Context<Self>) {
        let owner = self.owner.clone();
        let epoch = self.epoch;
        self.dismiss(w, cx);
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("引用文件夹".into()),
        });
        cx.spawn_in(w, async move |_, cx| {
            let Ok(Ok(Some(paths))) = picker.await else {
                return;
            };
            let Some(path) = paths.into_iter().next().filter(|p| p.is_absolute()) else {
                return;
            };
            let _ = owner.update_in(cx, |s, w, cx| {
                if s.epoch == epoch {
                    s.insert_attachment(&Choice::directory(path).attachment(), w, cx);
                }
            });
        })
        .detach();
    }
    fn change_tab(&mut self, artifacts: bool, w: &mut Window, cx: &mut Context<Self>) {
        if !artifacts && self.project.is_none() {
            return;
        }
        self.artifacts_tab = artifacts;
        w.focus(&self.tab_focus[usize::from(artifacts)], cx);
        cx.notify();
    }
}
