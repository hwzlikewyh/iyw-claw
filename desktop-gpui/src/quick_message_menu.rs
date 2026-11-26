use crate::{service::Service, workspace::Workspace, workspace_settings::quick_messages::Message};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::TextareaState,
    menu::{DropdownMenu, PopupMenu, PopupMenuItem},
    Disableable, Icon,
};
use gpui_kit::*;
use serde_json::json;

impl Workspace {
    pub(super) fn quick_message_menu(&self, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let draft = self.draft.downgrade();
        let api = self.api.clone();
        Button::new("composer-tools")
            .ghost()
            .size(px(24.))
            .rounded_full()
            .p_0()
            .text_color(crate::appearance::Colors::get(cx).muted_fg)
            .disabled(self.pending || self.busy || self.uploading)
            .icon(crate::sidebar_controls::icon(
                include_bytes!("../assets/settings/Plus.svg"),
                16.,
            ))
            .accessibility_label("添加")
            .tooltip("添加")
            .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, w, cx| {
                let file_owner = owner.clone();
                let reference_owner = owner.clone();
                let menu = menu
                    .min_w(px(192.))
                    .item(
                        PopupMenuItem::new("添加文件")
                            .icon(Icon::from(IconName::Paperclip))
                            .on_click(move |_, w, cx| {
                                let _ = file_owner.update(cx, |s, cx| s.pick_attachments(w, cx));
                            }),
                    )
                    .item(
                        PopupMenuItem::new("引用项目内容")
                            .icon(Icon::from(IconName::FolderSearch))
                            .on_click(move |_, w, cx| {
                                let owner = reference_owner.clone();
                                w.defer(cx, move |w, cx| {
                                    let _ =
                                        owner.update(cx, |s, cx| s.open_project_reference(w, cx));
                                });
                            }),
                    )
                    .separator();
                let draft = draft.clone();
                let api = api.clone();
                menu.submenu_with_icon(
                    Some(crate::sidebar_controls::icon(
                        include_bytes!("../assets/settings/MessageSquareText.svg"),
                        16.,
                    )),
                    "快捷消息",
                    w,
                    cx,
                    move |menu, w, cx| populate(menu, (draft.clone(), api.clone()), w, cx),
                )
            })
    }
}
fn populate(
    menu: PopupMenu,
    (draft, api): (WeakEntity<TextareaState>, Option<Service>),
    w: &Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let Some(api) = api else {
        return menu.label("未连接工作区");
    };
    cx.spawn_in(w, async move |view, cx| {
        let result = cx
            .background_executor()
            .spawn(async move { api.call::<Vec<Message>>("quick_messages_list", json!({})) })
            .await;
        let _ = view.update_in(cx, |state, w, cx| {
            state.rebuild(w, cx, |menu, _, _| match result {
                Ok(items) if items.is_empty() => menu.label("暂无快捷消息"),
                Ok(items) => items.into_iter().fold(menu, |menu, item| {
                    let draft = draft.clone();
                    menu.item(PopupMenuItem::new(item.label().to_owned()).on_click(
                        move |_, w, cx| {
                            if item.content.is_empty() {
                                return;
                            }
                            let draft = draft.clone();
                            let content = item.content.clone();
                            w.defer(cx, move |w, cx| {
                                let _ = draft.update(cx, |f, cx| {
                                    f.focus(w, cx);
                                    f.replace(content, w, cx);
                                });
                            });
                        },
                    ))
                }),
                Err(error) => menu.label(error),
            })
        });
    })
    .detach();
    menu.min_w(px(160.))
        .max_w(px(320.))
        .max_h(px(512.))
        .scrollable(true)
        .label("加载中...")
}
