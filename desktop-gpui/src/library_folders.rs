use super::*;
use crate::sidebar_controls::icon;
use gpui_kit::base::{Scrollbar, ScrollbarMode};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};
use std::rc::Rc;

const FOLDER_WIDTH: f32 = 224.;
const ROW_HEIGHT: f32 = 36.;
const TREE_INDENT: f32 = 12.;
const TOGGLE_WIDTH: f32 = 28.;
const SCROLL_WIDTH: f32 = 16.;
const TREE_HEADER_HEIGHT: f32 = 56.;
const PICKER_HEADER_HEIGHT: f32 = 84.;

impl Library {
    pub(super) fn open_folder_picker(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.owner.upgrade() else { return };
        let page = cx.weak_entity();
        let body = Rc::new(move |w: &mut Window, cx: &mut App| {
            page.update(cx, |s, cx| s.picker_body(w, cx).into_any_element())
                .unwrap_or_else(|_| div().into_any_element())
        });
        let modal = owner.update(cx, |s, cx| s.open_native_dialog(
            (crate::motion::DialogLayout::LibraryForm, "选择文件夹", body, Rc::new(|_| true)), w, cx,
        ));
        self.folder_picker = Some(modal.downgrade());
    }

    pub(super) fn dismiss_folder_picker(&mut self, w: &mut Window, cx: &mut App) {
        if let Some(dialog) = self.folder_picker.take() {
            crate::native_dialog::NativeDialog::dismiss(&dialog, w, cx);
        }
    }

    fn picker_body(&self, w: &Window, cx: &Context<Self>) -> Div {
        let available = (w.viewport_size().height * 0.8 - px(PICKER_HEADER_HEIGHT)).max(px(ROW_HEIGHT));
        v_flex().relative().min_h_0().p_4().gap_6().text_color(Colors::get(cx).foreground)
            .child(div().pr_10().text_lg().line_height(px(28.)).font_weight(FontWeight::MEDIUM).child("选择文件夹"))
            .child(close_control("close-folder-picker", "关闭弹窗", cx)
                .on_click(cx.listener(|s, _, w, cx| s.dismiss_folder_picker(w, cx))))
            .child(self.folders((available, true), cx))
    }

    pub(super) fn folders(&self, (height, picker): (Pixels, bool), cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let folders = self.tree.as_ref().map_or(&[][..], |t| t.folders.as_slice());
        let rows = self.folder_rows(folders);
        let content_height = px(TREE_HEADER_HEIGHT + rows.len().max(1) as f32 * ROW_HEIGHT);
        let overflow = content_height > height;
        let heading = div()
            .h(px(40.))
            .flex()
            .items_center()
            .px_2()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(c.muted_fg)
            .child(text("文件夹"));
        let mut content = v_flex()
            .p_2()
            .when(overflow, |v| v.pr(px(8. + SCROLL_WIDTH)))
            .child(heading)
            .when(rows.is_empty() && !self.loading, |v| v.child(div().px_3().text_sm().text_color(c.muted_fg)
                .child("当前库暂无可用文件夹。")));
        for (depth, f) in rows {
            content = content.child(self.folder_row(f, depth, cx));
        }
        let list = div()
            .id("library-folder-tree")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.folder_scroll)
            .child(content);
        div()
            .relative()
            .when(picker, |v| v.w_full().h(content_height.min(height)))
            .when(!picker, |v| v.h_full().w(px(FOLDER_WIDTH)).border_r_1())
            .max_w_full()
            .flex_shrink_0()
            .border_color(c.border)
            .child(list)
            .when(overflow, |v| {
                v.child(
                    Scrollbar::vertical(&self.folder_scroll)
                        .mode(ScrollbarMode::Always)
                        .styles(move |s| {
                            s.track(|t| t.width(px(SCROLL_WIDTH))).thumb(|t| {
                                t.width(px(9.)).radius(px(6.)).bg(c.muted_fg.opacity(0.78))
                            })
                        }),
                )
            })
    }
    fn folder_rows<'a>(&self, folders: &'a [Folder]) -> Vec<(usize, &'a Folder)> {
        let mut rows = Vec::new();
        let mut stack: Vec<_> = folders.iter().rev().map(|f| (0, f)).collect();
        while let Some((depth, f)) = stack.pop() {
            rows.push((depth, f));
            if !self.collapsed.contains(&f.folder_id) {
                stack.extend(f.children.iter().rev().map(|child| (depth + 1, child)));
            }
        }
        rows
    }
    fn folder_row(&self, f: &Folder, depth: usize, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let active = f.folder_id == self.folder;
        let id = f.folder_id.clone();
        let image = if active {
            include_bytes!("../assets/dialog/FolderOpen.svg").as_slice()
        } else {
            include_bytes!("../assets/dialog/Folder.svg").as_slice()
        };
        let hint=f.folder_name.clone();
        let select = Button::new(SharedString::from(format!("dir-{id}")))
            .tooltip(move |w,cx|gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w,cx))
            .accessibility_label(f.folder_name.clone())
            .h(px(ROW_HEIGHT))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap_2()
            .pr_2()
            .rounded(px(6.))
            .text_sm()
            .hover(move |s| s.bg(c.muted))
            .child(icon(image, 16.).text_color(c.muted_fg).flex_shrink_0())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(text(f.folder_name.clone())),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(text(f.file_count.to_string())),
            )
            .on_click(cx.listener(move |s, _, w, cx| s.select_folder(id.clone(), w, cx)));
        let owner = cx.weak_entity();
        let parent = (f.folder_id.clone(), f.folder_name.clone());
        let row = h_flex()
            .id(SharedString::from(format!("folder-actions-{}", f.folder_id)))
            .h(px(ROW_HEIGHT))
            .min_w_0()
            .rounded(px(7.))
            .when(active, |r| r.bg(c.muted))
            .child(self.folder_toggle(f, cx))
            .child(select)
            .context_menu(move |menu, w, _| {
                let (owner, parent) = (owner.clone(), parent.clone());
                menu.min_w(w.rem_size() * 11.).item(
                    PopupMenuItem::new("新建文件夹")
                        .icon(icon(crate::chrome::FOLDER_PLUS, 16.))
                        .on_click(move |_, w, cx| {
                            let _ = owner.update(cx, |s, cx| s.create_folder(parent.clone(), w, cx));
                        }),
                )
            });
        div().pl(px(depth as f32 * TREE_INDENT)).child(row)
    }
    fn folder_toggle(&self, f: &Folder, cx: &Context<Self>) -> AnyElement {
        if f.children.is_empty() {
            return div().w(px(TOGGLE_WIDTH)).flex_shrink_0().into_any_element();
        }
        let id = f.folder_id.clone();
        let expanded = !self.collapsed.contains(&id);
        let c = Colors::get(cx);
        let label = format!("{} {}", if expanded { "收起" } else { "展开" }, f.folder_name);
        Button::new(SharedString::from(format!("toggle-{id}")))
            .size(px(TOGGLE_WIDTH))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .rounded(px(4.))
            .aria_expanded(expanded)
            .accessibility_label(label.clone())
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(label.clone()).build(w, cx))
            .focus_visible(move |v| v.bg(c.muted).text_color(c.primary_text()))
            .hover(move |s| s.bg(c.muted))
            .child(
                icon(include_bytes!("../assets/dialog/ChevronRight.svg"), 12.)
                    .text_color(c.muted_fg)
                    .transform(Transformation::rotate(percentage(if expanded {
                        0.25
                    } else {
                        0.
                    }))),
            )
            .on_click(cx.listener(move |s, _, _, cx| {
                if !s.collapsed.remove(&id) {
                    s.collapsed.insert(id.clone());
                }
                if let Some(dialog) = &s.folder_picker {
                    let _ = dialog.update(cx, |_, cx| cx.notify());
                }
                cx.notify();
            }))
            .into_any_element()
    }
}
