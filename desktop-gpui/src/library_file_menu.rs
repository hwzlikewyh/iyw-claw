use super::*;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    button::{Button as Trigger, ButtonVariants},
    popover::{Popover, PopoverState},
    Icon, Sizable,
};

const ITEMS: &[(&str, &[u8])] = &[
    ("查看文档", include_bytes!("../assets/account/Eye.svg")),
    ("设计·解析", include_bytes!("../assets/dialog/FileCog.svg")),
    ("详细信息", include_bytes!("../assets/dialog/Info.svg")),
    ("切片管理", include_bytes!("../assets/dialog/Scissors.svg")),
    ("重命名", include_bytes!("../assets/dialog/Pencil.svg")),
    ("移动到", include_bytes!("../assets/dialog/FolderInput.svg")),
    (
        "刷新状态",
        include_bytes!("../assets/settings/RefreshCw.svg"),
    ),
    ("下载", include_bytes!("../assets/dialog/Download.svg")),
    ("删除", include_bytes!("../assets/dialog/Trash2.svg")),
];

#[derive(Clone)]
struct FileActions {
    owner: WeakEntity<Library>,
    id: SharedString,
    scope: Option<String>,
    category: u8,
    folder: String,
}

impl Library {
    pub(in crate::library_page) fn file_menu(
        &self,
        file: &Value,
        cx: &Context<Self>,
    ) -> AnyElement {
        let target = FileActions {
            owner: cx.weak_entity(),
            id: field(file, "fileId").to_owned().into(),
            scope: self.tree.as_ref().map(|t| t.scope.clone()),
            category: self.category,
            folder: self.folder.clone(),
        };
        let key = SharedString::from(format!("library-actions-{}", field(file, "fileId")));
        let trigger = Trigger::new(key.clone())
            .ghost()
            .small()
            .accessibility_label("更多操作")
            .when(!self.dialog_open, |button| button.tooltip("更多操作"))
            .w(px(32.))
            .h(px(32.))
            .rounded_full()
            .icon(IconName::Ellipsis);
        Popover::new(SharedString::from(format!("popover-{key}")))
            .anchor(Anchor::TopRight)
            .offset(px(4.))
            .appearance(false)
            .trigger(trigger)
            .content(move |_, w, cx| target.content(w, cx))
            .into_any_element()
    }
}
impl FileActions {
    fn choose(&self, label: &'static str, w: &mut Window, cx: &mut App) {
        let _ = self.owner.update(cx, |s, cx| {
            if s.category == self.category
                && s.folder == self.folder
                && s.tree.as_ref().map(|t| &t.scope) == self.scope.as_ref()
            {
                let current = s.files.list.iter().find(|file| file["fileId"] == self.id.as_str());
                if let Some(file) = current {
                    s.choose(label, file.clone(), w, cx);
                }
            }
        });
    }
    fn content(&self, w: &mut Window, cx: &mut Context<PopoverState>) -> impl IntoElement {
        let colors = Colors::get(cx);
        let handles = w.use_keyed_state("library-menu-keys", cx, |_, cx| {
            (0..ITEMS.len())
                .map(|_| cx.focus_handle())
                .collect::<Vec<_>>()
        });
        let handles = handles.read(cx).clone();
        let mut body = v_flex()
            .p(px(4.))
            .w(rems(11.))
            .bg(colors.background)
            .rounded(px(18.))
            .font(crate::dialog_controls::font())
            .text_sm()
            .text_color(colors.foreground);
        for (i, &(label, data)) in ITEMS.iter().enumerate() {
            if label == "重命名" {
                body = body.child(div().h(px(1.)).my_1().bg(colors.border));
            }
            let color = if label == "删除" {
                colors.danger()
            } else {
                colors.foreground
            };
            let target = self.clone();
            let popover = cx.weak_entity();
            let item = div()
                .id(label)
                .role(Role::MenuItem)
                .aria_label(label)
                .cursor_pointer()
                .justify_start()
                .track_focus(&handles[i])
                .w_full()
                .h(px(36.))
                .px_3()
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(12.))
                .hover(move |s| s.bg(colors.muted))
                .focus(move |s| s.bg(colors.muted))
                .text_color(color)
                .child(Icon::default().data(data).size(px(16.)).text_color(color))
                .child(text(label))
                .on_click(move |_, w, cx| {
                    let _ = popover.update(cx, |s, cx| s.dismiss(w, cx));
                    let target = target.clone();
                    w.defer(cx, move |w, cx| target.choose(label, w, cx));
                });
            body = body.child(item);
        }
        let popup = cx.weak_entity();
        let target = self.clone();
        let max_height = w.viewport_size().height - px(16.);
        div()
            .id("library-file-actions")
            .role(Role::Menu)
            .aria_label("文件操作")
            .max_h(max_height)
            .overflow_y_scroll()
            .rounded(px(18.))
            .shadow_xl()
            .child(body)
            .on_key_down(move |e, w, cx| {
                let current = handles.iter().position(|h| h.is_focused(w));
                let n = handles.len();
                let next = match e.keystroke.key.as_str() {
                    "enter" | "space" => {
                        if let Some(i) = current {
                            let _ = popup.update(cx, |p, cx| p.dismiss(w, cx));
                            let target = target.clone();
                            w.defer(cx, move |w, cx| target.choose(ITEMS[i].0, w, cx));
                            cx.stop_propagation();
                        }
                        return;
                    }
                    "down" => current.map_or(0, |i| (i + 1) % n),
                    "up" => current.map_or(n - 1, |i| (i + n - 1) % n),
                    "home" => 0,
                    "end" => n - 1,
                    "escape" | "tab" => {
                        let _ = popup.update(cx, |p, cx| p.dismiss(w, cx));
                        return;
                    }
                    _ => return,
                };
                w.focus(&handles[next], cx);
                cx.stop_propagation();
            })
    }
}
