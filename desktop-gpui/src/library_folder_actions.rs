use super::*;
use crate::sidebar_controls::icon;
use gpui_kit::component::tooltip::Tooltip;

const CREATE: &str = "新建文件夹";

fn path_to<'a>(folder: &'a Folder, id: &str) -> Option<Vec<&'a Folder>> {
    if folder.folder_id == id {
        return Some(vec![folder]);
    }
    let mut path = folder.children.iter().find_map(|child| path_to(child, id))?;
    path.push(folder);
    Some(path)
}

impl Library {
    fn path_entries(&self) -> Vec<&Folder> {
        let mut path = self
            .tree
            .as_ref()
            .and_then(|t| t.folders.iter().find_map(|f| path_to(f, &self.folder)))
            .unwrap_or_default();
        path.reverse();
        path
    }

    pub(super) fn folder_path(&self) -> String {
        self.path_entries().iter().map(|f| f.folder_name.as_str()).collect::<Vec<_>>().join(" / ")
    }

    pub(super) fn create_folder(&mut self, (id, name): (String, String), w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || !self.tree.as_ref().is_some_and(|t| t.folders.iter().any(|f| f.contains(&id))) {
            return;
        }
        self.collapsed.remove(&id);
        self.dismiss_folder_picker(w, cx);
        let parent = json!({"folderId":id, "folderName":name});
        actions::dialog::open(self, (CREATE, parent), w, cx);
        cx.notify();
    }

    pub(super) fn created_folder(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        // 清空搜索时的 Change 事件不能打断新目录树的加载。
        self.tree = None;
        self.folder = id;
        self.files = Files::default();
        self.page = 1;
        self.search.update(cx, |input, cx| input.set_value("", w, cx));
        self.load_tree(cx);
    }

    fn breadcrumbs(&self, path: &[&Folder], cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut crumbs = h_flex().min_w_0().flex_wrap().gap_1().text_sm();
        for (index, entry) in path.iter().enumerate() {
            let id = entry.folder_id.clone();
            let label = entry.folder_name.clone();
            let hint = label.clone();
            let crumb = Button::new(("library-crumb", index))
                .accessibility_label(label.clone())
                .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
                .max_w(rems(13.))
                .min_w_0()
                .p_1()
                .rounded(px(4.))
                .hover(move |s| s.bg(c.muted))
                .focus_visible(move |s| s.bg(c.muted).text_color(c.primary_text()))
                .child(div().truncate().child(text(label)))
                .on_click(cx.listener(move |s, _, w, cx| s.select_folder(id.clone(), w, cx)));
            crumbs = crumbs
                .when(index > 0, |row| {
                    row.child(
                        icon(include_bytes!("../assets/dialog/ChevronRight.svg"), 12.).text_color(c.muted_fg),
                    )
                })
                .child(crumb);
        }
        crumbs
    }

    pub(super) fn folder_toolbar(&self, narrow: bool, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let path = self.path_entries();
        let disabled = path.is_empty() || self.busy;
        let create = outline("library-new-folder", CREATE, crate::chrome::FOLDER_PLUS, cx)
            .disabled(disabled)
            .on_click(cx.listener(|s, _, w, cx| {
                s.create_folder((s.folder.clone(), s.folder_path()), w, cx);
            }));
        let upload = outline("library-upload", "上传", include_bytes!("../assets/dialog/Upload.svg"), cx)
            .accessibility_label("上传文件")
            .disabled(disabled)
            .bg(c.foreground)
            .text_color(c.background)
            .border_color(transparent_black())
            .hover(move |s| s.bg(c.foreground.opacity(0.90)))
            .on_click(cx.listener(|s, _, w, cx| s.pick_uploads(w, cx)));
        let actions = h_flex().gap_2().flex_wrap().child(create).child(upload);
        v_flex()
            .gap_4()
            .child(
                h_flex().flex_wrap().justify_between().gap_3().child(self.breadcrumbs(&path, cx)).child(actions),
            )
            .when(narrow, |v| {
                v.child(
                    outline(
                        "library-folder-picker",
                        "选择文件夹",
                        include_bytes!("../assets/dialog/FolderOpen.svg"),
                        cx,
                    )
                    .h(rems(2.75))
                    .w_full()
                    .justify_start()
                    .on_click(cx.listener(|s, _, w, cx| s.open_folder_picker(w, cx))),
                )
            })
    }
}

fn outline(id: &'static str, label: &'static str, glyph: &'static [u8], cx: &App) -> Button {
    let c = Colors::get(cx);
    Button::new(id)
        .accessibility_label(label)
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .px_3()
        .h(px(36.))
        .rounded_full()
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .border_1()
        .border_color(c.border)
        .bg(c.background)
        .hover(move |s| s.bg(c.muted))
        .focus_visible(move |s| s.border_color(c.primary))
        .styles(|s| s.disabled(|v| v.opacity(0.5)))
        .child(icon(glyph, 16.))
        .child(text(label))
}
