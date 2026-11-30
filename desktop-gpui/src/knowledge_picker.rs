use crate::{
    knowledge_data::{self as data, Choice, File, FilePage, Folder, Selection},
    native_dialog::NativeDialog,
    service::Service,
    workspace::Workspace,
};
use gpui_kit::{
    component::input::{InputEvent, InputState},
    *,
};
use serde_json::json;
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

#[path = "knowledge_picker_load.rs"]
mod load;
#[path = "knowledge_picker_row.rs"]
mod row;
#[path = "knowledge_picker_tree.rs"]
mod tree;
#[path = "knowledge_picker_view.rs"]
mod view;

#[derive(Default)]
struct Files {
    items: Vec<File>,
    total: usize,
    next_page: usize,
    busy: bool,
    error: Option<String>,
}
struct Picker {
    owner: WeakEntity<Workspace>,
    epoch: u64,
    api: Service,
    modal: Option<WeakEntity<NativeDialog>>,
    scale: Rc<Cell<f32>>,
    initial: Option<Selection>,
    selection: Option<Selection>,
    loading: bool,
    saving: bool,
    error: Option<String>,
    category: u8,
    query: Entity<InputState>,
    folders: [Option<Result<Vec<Folder>, String>>; 2],
    expanded: HashSet<(u8, String)>,
    files: HashMap<(u8, String), Files>,
    rows: Vec<tree::Row>,
}

impl Workspace {
    pub(crate) fn open_knowledge(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_count > 0 || self.pending || self.busy {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let initial = Selection::from_content(&self.draft.read(cx).content());
        let (owner, epoch) = (cx.weak_entity(), self.epoch);
        let picker = cx.new(|cx| Picker::new((owner, epoch, api), initial, w, cx));
        let body = picker.clone();
        let guard = picker.downgrade();
        let focus = self.draft.read(cx).focus_handle(cx);
        let modal = self.open_native_dialog(
            (
                crate::motion::DialogLayout::Knowledge,
                "云端知识库",
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(move |cx| guard.upgrade().is_none_or(|p| !p.read(cx).saving)),
            ),
            w,
            cx,
        );
        modal.update(cx, |m, _| m.return_focus_to(focus));
        picker.update(cx, |p, cx| {
            p.modal = Some(modal.downgrade());
            p.scale = modal.read(cx).scale.clone();
            p.load_selection(cx);
        });
    }
}

impl Picker {
    fn new(
        (owner, epoch, api): (WeakEntity<Workspace>, u64, Service),
        initial: Option<Selection>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new(w, cx).placeholder("按名称筛选文件夹"));
        cx.subscribe(&query, |s, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                s.refresh_rows(cx);
            }
        })
        .detach();
        Self {
            owner,
            epoch,
            api,
            initial,
            query,
            modal: None,
            scale: Rc::new(Cell::new(1.)),
            selection: None,
            loading: false,
            saving: false,
            error: None,
            category: 0,
            folders: std::array::from_fn(|_| None),
            expanded: HashSet::new(),
            files: HashMap::new(),
            rows: vec![],
        }
    }
    fn change_category(&mut self, category: u8, w: &mut Window, cx: &mut Context<Self>) {
        if self.category == category || self.saving {
            return;
        }
        self.category = category;
        self.query
            .update(cx, |input, cx| input.set_value("", w, cx));
        if self.folders[category as usize].is_none() {
            self.load_folders(cx);
        }
        self.refresh_rows(cx);
    }
    fn chosen(&self, choice: &Choice) -> bool {
        self.selection
            .as_ref()
            .is_some_and(|s| s.selected.iter().any(|c| c.key() == choice.key()))
    }
    fn toggle(&mut self, choice: &Choice, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let Some(selection) = &mut self.selection else {
            return;
        };
        let key = choice.key();
        if let Some(index) = selection.selected.iter().position(|s| s.key() == key) {
            selection.selected.remove(index);
        } else if selection.selected.len() < data::LIMIT {
            selection.selected.push(choice.clone());
        } else {
            self.error = Some(format!("最多选择 {} 个文件夹或文件", data::LIMIT));
            cx.notify();
            return;
        }
        self.error = None;
        self.refresh_rows(cx);
    }
    fn expand(&mut self, id: &str, cx: &mut Context<Self>) {
        let key = (self.category, id.to_owned());
        if !self.expanded.remove(&key) {
            self.expanded.insert(key);
        }
        self.refresh_rows(cx);
    }
    fn clear(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        if let Some(selection) = &mut self.selection {
            selection.selected.clear();
        }
        self.error = None;
        self.refresh_rows(cx);
    }
    fn save(&mut self, w: &Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let Some(selection) = self.selection.clone() else {
            return;
        };
        let api = self.api.clone();
        self.saving = true;
        self.error = None;
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(
                    async move { data::scoped(&api, &selection.scope, || Ok(selection.clone())) },
                )
                .await;
            let _ = view.update_in(cx, |p, w, cx| {
                p.saving = false;
                match result.and_then(|s| p.apply(s, w, cx)) {
                    Ok(()) => {
                        if let Some(modal) = &p.modal {
                            NativeDialog::dismiss(modal, w, cx);
                        }
                    }
                    Err(error) => {
                        eprintln!("知识库选择未应用：{error}");
                        p.error = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn apply(&self, selection: Selection, w: &mut Window, cx: &mut App) -> Result<(), String> {
        self.owner
            .update(cx, |s, cx| {
                if s.epoch != self.epoch || s.pending || s.busy {
                    return Err("当前对话已变化，请重新选择".into());
                }
                s.set_knowledge_selection(selection, w, cx)
            })
            .map_err(|_| "当前对话已关闭")?
    }
}
