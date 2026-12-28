use super::*;
use crate::{motion::DialogLayout, native_dialog::NativeDialog};
use std::rc::Rc;
#[path = "library_dialog_mutation.rs"]
mod mutation;
#[path = "library_point_view.rs"]
mod point_view;
#[path = "library_point_editor.rs"]
mod points;
#[path = "library_dialog_view.rs"]
pub(in crate::library_page) mod view;

const NAME_LIMIT: usize = 180;
const FOLDER_NAME_LIMIT: usize = 100;
const CREATE_FOLDER: &str = "新建文件夹";
const TITLE_LIMIT: usize = 200;
const CONTENT_LIMIT: usize = 5000;
const QUESTION_LIMIT: usize = 1000;

struct FileDialog {
    api: Service,
    owner: WeakEntity<Library>,
    modal: Option<WeakEntity<NativeDialog>>,
    scope: String,
    category: u8,
    file: Value,
    folders: Vec<(String, String)>,
    action: &'static str,
    name: Entity<InputState>,
    question: Entity<InputState>,
    content: Entity<TextareaState>,
    destination: String,
    point: Option<Value>,
    points: Vec<Value>,
    busy: bool,
    loading: bool,
    error: String,
    read: Option<Task<()>>,
}

pub(in crate::library_page) fn open(
    library: &Library,
    (action, file): (&'static str, Value),
    w: &mut Window,
    cx: &mut Context<Library>,
) {
    let (Some(tree), Some(workspace)) = (&library.tree, library.owner.upgrade()) else {
        return;
    };
    let data = (
        library.api.clone(),
        cx.weak_entity(),
        tree.scope.clone(),
        library.category,
        if action == CREATE_FOLDER { Vec::new() } else { flatten(&tree.folders) },
    );
    let form = cx.new(|cx| FileDialog::new((action, file), data, w, cx));
    let body = form.clone();
    let guard = form.downgrade();
    let modal = workspace.update(cx, |s, cx| {
        s.open_native_dialog(
            (
                layout(action),
                action,
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(move |cx| guard.upgrade().is_none_or(|s| !s.read(cx).busy)),
            ),
            w,
            cx,
        )
    });
    form.update(cx, |s, cx| {
        s.modal = Some(modal.downgrade());
        if action == "切片管理" {
            s.load_points(cx);
        }
        if matches!(action, "重命名" | CREATE_FOLDER) {
            s.name.update(cx, |input, cx| {
                input.focus(w, cx);
                input.set_selected_range(0..input.value().len(), cx);
            });
        }
    });
}

fn layout(action: &str) -> DialogLayout {
    match action {
        "详细信息" => DialogLayout::ProjectReference,
        "切片管理" => DialogLayout::LibraryPoints,
        _ => DialogLayout::LibraryForm,
    }
}
fn flatten(folders: &[Folder]) -> Vec<(String, String)> {
    let mut stack: Vec<_> = folders.iter().rev().map(|f| (0, f)).collect();
    let mut result = Vec::new();
    while let Some((depth, f)) = stack.pop() {
        result.push((
            f.folder_id.clone(),
            format!("{}{}", "　".repeat(depth), f.folder_name),
        ));
        stack.extend(f.children.iter().rev().map(|f| (depth + 1, f)));
    }
    result
}
impl FileDialog {
    fn new(
        (action, file): (&'static str, Value),
        (api, owner, scope, category, folders): (
            Service,
            WeakEntity<Library>,
            String,
            u8,
            Vec<(String, String)>,
        ),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| InputState::new(w, cx)
            .placeholder(if action == CREATE_FOLDER { "文件夹名称" } else { "" })
            .default_value(field(&file, "fileName")));
        let question = cx.new(|cx| InputState::new(w, cx));
        let content = cx.new(|cx| TextareaState::new(w, cx));
        for (is_name, input) in [(true, &name), (false, &question)] {
            cx.subscribe_in(
                input,
                w,
                move |s: &mut Self, input, event: &InputEvent, w, cx| {
                    if is_name && s.action == CREATE_FOLDER && matches!(event, InputEvent::PressEnter { .. })
                        && input.update(cx, |i, cx| i.marked_text_range(w, cx).is_none())
                    {
                        return s.submit(w, cx);
                    }
                    let limit = if !is_name {
                        QUESTION_LIMIT
                    } else if s.action == CREATE_FOLDER {
                        FOLDER_NAME_LIMIT
                    } else if s.action == "重命名" {
                        NAME_LIMIT
                    } else {
                        TITLE_LIMIT
                    };
                    if matches!(event, InputEvent::Change) {
                        let value = input.read(cx).value();
                        if value.chars().count() > limit {
                            let bounded = value.chars().take(limit).collect::<String>();
                            input.update(cx, |s, cx| s.set_value(bounded, w, cx));
                        }
                    }
                    cx.notify();
                },
            )
            .detach();
        }
        cx.subscribe_in(
            &content,
            w,
            |_: &mut Self, input, event: &InputEvent, w, cx| {
                if matches!(event, InputEvent::Change)
                    && input.read(cx).value().chars().count() > CONTENT_LIMIT
                {
                    let bounded = input
                        .read(cx)
                        .value()
                        .chars()
                        .take(CONTENT_LIMIT)
                        .collect::<String>();
                    input.update(cx, |s, cx| s.set_value(bounded, w, cx));
                }
                cx.notify();
            },
        )
        .detach();
        Self {
            api,
            owner,
            modal: None,
            scope,
            category,
            folders,
            action,
            destination: field(&file, "folderId").to_owned(),
            file,
            name,
            question,
            content,
            point: None,
            points: vec![],
            busy: false,
            loading: false,
            error: String::new(),
            read: None,
        }
    }
    fn dismiss(&self, w: &mut Window, cx: &mut App) {
        if !self.busy {
            if let Some(modal) = &self.modal {
                NativeDialog::dismiss(modal, w, cx);
            }
        }
    }
    fn show_points(&mut self, cx: &mut Context<Self>) {
        self.action = "切片管理";
        self.point = None;
        self.error.clear();
        if let Some(modal) = &self.modal {
            let _ = modal.update(cx, |m, cx| {
                m.set_title("切片管理", cx);
                m.set_layout(DialogLayout::LibraryPoints, cx);
            });
        }
        self.load_points(cx);
    }
    fn input(&self) -> Value {
        json!({"scope":self.scope,"category":self.category,"fileId":self.file["fileId"]})
    }
}
