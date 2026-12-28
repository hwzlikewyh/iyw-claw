use super::*;
use crate::reply_artifacts::view::artifact_label;
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button as Trigger, ButtonVariants},
        menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
    },
};

const SPLIT_WIDTH: f32 = 768.;
const LIST_WIDTH_REM: f32 = 18.;
const HEIGHT_REM: f32 = 42.;

pub(super) struct Collection {
    pub(super) items: Vec<Artifact>,
    pub(super) root: Option<PathBuf>,
    pub(super) mobile_preview: bool,
    pub(super) showing: bool,
    scroll: ScrollHandle,
}

impl Collection {
    pub(super) fn split(w: &Window) -> bool {
        w.viewport_size().width >= px(SPLIT_WIDTH)
    }

    pub(super) fn height(w: &Window) -> Pixels {
        (w.viewport_size().height - px(32.)).min(w.rem_size() * HEIGHT_REM)
    }
}

impl Workspace {
    pub(in crate::reply_artifacts) fn open_reply_artifact_collection(
        &mut self,
        items: Vec<Artifact>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = items.first().cloned() else {
            return;
        };
        if !self.reply_artifacts.contains(&item) {
            return;
        }
        let list = Collection {
            items,
            root: self
                .project
                .as_ref()
                .map(|project| PathBuf::from(&project.path)),
            mobile_preview: false,
            showing: Collection::split(w),
            scroll: ScrollHandle::new(),
        };
        self.present_artifact(
            (item, list.root.clone(), vec![], false, false, Some(list)),
            w,
            cx,
        );
    }
}

impl Preview {
    pub(super) fn sync_collection(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.collection.as_mut() else {
            return;
        };
        let show = self.fullscreen || Collection::split(w) || list.mobile_preview;
        if show == list.showing {
            return;
        }
        list.showing = show;
        if show {
            self.replace_item(self.item.clone(), w, cx);
        } else {
            self.body = None;
            self.menu = None;
            self.photo.clear(cx);
            cx.notify();
        }
    }

    pub(super) fn back_to_list(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(list) = self.collection.as_mut() {
            list.mobile_preview = false;
            self.sync_collection(w, cx);
        }
    }

    fn select_row(&mut self, (id, open): (i64, bool), w: &mut Window, cx: &mut Context<Self>) {
        if self.operations.read(cx).busy() {
            return;
        }
        let Some(list) = self.collection.as_mut() else {
            return;
        };
        let Some(item) = list.items.iter().find(|entry| entry.id == id).cloned() else {
            return;
        };
        list.mobile_preview = true;
        if !list.showing || self.item.id != id {
            list.showing = true;
            self.replace_item(item, w, cx);
        }
        if open && self.item.status == "available" {
            self.open(cx);
        }
    }

    pub(super) fn list(&self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let list = self.collection.as_ref()?;
        let split = Collection::split(w);
        if self.fullscreen || (!split && list.showing) {
            return None;
        }
        let c = Colors::get(cx);
        let total =
            artifact_label("currentReplyCount").replace("{count}", &list.items.len().to_string());
        let title = artifact_label("currentReplyTitle");
        let heading = v_flex()
            .flex_shrink_0()
            .border_b_1()
            .border_color(c.border)
            .p_3()
            .pr_12()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(title)),
            )
            .child(div().text_xs().text_color(c.muted_fg).child(total));
        let rows = v_flex()
            .id("reply-files")
            .role(Role::Region)
            .aria_label(title)
            .track_scroll(&list.scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .p_1()
            .children(list.items.iter().map(|item| self.row(item, list, cx)));
        Some(
            v_flex()
                .h_full()
                .min_h_0()
                .flex_shrink_0()
                .when(split, |v| {
                    v.w(w.rem_size() * LIST_WIDTH_REM)
                        .border_r_1()
                        .border_color(c.border)
                })
                .when(!split, |v| v.w_full())
                .bg(c.panel.opacity(0.3))
                .child(heading)
                .child(rows),
        )
    }

    fn row(&self, item: &Artifact, list: &Collection, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let id = item.id as usize;
        let owner = cx.weak_entity();
        let context = owner.clone();
        let label = artifact_label("moreActions");
        let more = Trigger::new(("reply-more", id))
            .ghost()
            .size_6()
            .icon(Icon::from(IconName::Ellipsis).size_3p5())
            .accessibility_label(label)
            .tooltip(label)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                menu_for(menu, (owner.clone(), id), cx)
            });
        h_flex()
            .id(("reply-file", id))
            .group("reply-file-row")
            .min_w_0()
            .flex_shrink_0()
            .rounded_md()
            .pr_1()
            .when(self.item.id == item.id, |v| v.bg(c.muted))
            .hover(move |v| v.bg(c.muted))
            .child(self.select_button(item, list, cx))
            .child(
                div()
                    .flex_shrink_0()
                    .opacity(0.)
                    .group_hover("reply-file-row", |v| v.opacity(1.))
                    .in_focus(|v| v.opacity(1.))
                    .child(more),
            )
            .context_menu(move |menu, _, cx| menu_for(menu, (context.clone(), id), cx))
    }

    fn select_button(&self, item: &Artifact, list: &Collection, cx: &Context<Self>) -> Button {
        let c = Colors::get(cx);
        let (_, icon, color) = item.visual();
        let id = item.id;
        let title = item.display_name.clone();
        let detail = crate::artifact_kind::metadata(
            (&item.kind, &item.path, &item.status),
            &item.created_at,
            list.root.as_deref(),
        );
        let glyph = h_flex()
            .flex_shrink_0()
            .size_8()
            .rounded_md()
            .justify_center()
            .bg(rgb(color))
            .border_1()
            .border_color(white().opacity(0.2))
            .child(Icon::from(icon).size_4().text_color(white()));
        Button::new(("reply-open", id as usize))
            .accessibility_label(format!("预览成果：{title}"))
            .aria_toggled((self.item.id == id).into())
            .disabled(self.operations.read(cx).busy())
            .flex()
            .items_center()
            .min_w_0()
            .flex_1()
            .p_2()
            .gap_2()
            .focus_visible(move |v| v.bg(c.muted).rounded_md().text_color(c.primary_text()))
            .child(glyph)
            .child(row_label(title, detail, c))
            .when(item.status != "available", |v| {
                v.child(
                    Icon::from(IconName::CircleAlert)
                        .size_3p5()
                        .text_color(c.danger()),
                )
            })
            .on_click(cx.listener(move |s, event: &ClickEvent, w, cx| {
                s.select_row((id, event.click_count() == 2), w, cx)
            }))
    }
}

fn row_label(title: String, detail: String, c: Colors) -> Div {
    v_flex()
        .min_w_0()
        .flex_1()
        .items_start()
        .child(div().max_w_full().text_sm().truncate().child(text(title)))
        .child(
            div()
                .max_w_full()
                .text_xs()
                .truncate()
                .text_color(c.muted_fg)
                .child(text(detail)),
        )
}

fn menu_for(
    mut menu: PopupMenu,
    (owner, id): (WeakEntity<Preview>, usize),
    cx: &mut App,
) -> PopupMenu {
    let Some(entity) = owner.upgrade() else {
        return menu;
    };
    let view = entity.read(cx);
    let Some(list) = &view.collection else {
        return menu;
    };
    let Some(item) = list.items.iter().find(|v| v.id as usize == id).cloned() else {
        return menu;
    };
    let ops = view.operations.clone();
    let key = item.id;
    menu = menu.item(
        PopupMenuItem::new("预览")
            .icon(Icon::from(IconName::Eye))
            .disabled(ops.read(cx).busy())
            .on_click(move |_, w, cx| {
                let _ = owner.update(cx, |s, cx| s.select_row((key, false), w, cx));
            }),
    );
    ops.update(cx, |s, cx| {
        let menu = s.menu(menu, item.clone(), cx);
        s.channel_menu(menu, item, cx)
    })
}
