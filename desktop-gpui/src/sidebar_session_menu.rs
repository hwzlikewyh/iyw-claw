use crate::{service::Conversation, workspace::Workspace};
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{
        menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
        tooltip::Tooltip,
        Icon,
    },
    *,
};
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Default)]
struct Favorites(BTreeSet<String>);
impl Global for Favorites {}

pub(crate) fn load_favorites(cx: &mut App) {
    if cx.has_global::<Favorites>() {
        return;
    }
    match favorites() {
        Ok(items) => cx.set_global(Favorites(items)),
        Err(error) => eprintln!("读取会话收藏失败：{error}"),
    }
}

pub(crate) fn is_favorite(chat: &Conversation, cx: &App) -> bool {
    cx.try_global::<Favorites>()
        .is_some_and(|items| items.0.contains(&favorite_key(chat)))
}

fn favorites_path() -> Result<std::path::PathBuf, String> {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .map(|p| {
            p.join("iyw-claw-gpui-workspace")
                .join("favorite-conversations.json")
        })
        .ok_or_else(|| "无法定位收藏目录".into())
}
fn favorites() -> Result<BTreeSet<String>, String> {
    match std::fs::read(favorites_path()?) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeSet::new()),
        Err(e) => Err(e.to_string()),
    }
}
fn favorite_key(c: &Conversation) -> String {
    format!("{}:{}:{}", c.agent_type, c.id, c.created_at)
}
fn toggle_favorite(c: &Conversation, cx: &mut App) -> Result<(), String> {
    let mut items = favorites()?;
    let key = favorite_key(c);
    if !items.remove(&key) {
        items.insert(key);
    }
    let bytes = serde_json::to_vec(&items).map_err(|e| e.to_string())?;
    let path = favorites_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, bytes).map_err(|e| e.to_string())?;
    cx.set_global(Favorites(items));
    cx.refresh_windows();
    Ok(())
}

pub(crate) fn row(button: Button, chat: &Conversation, cx: &Context<Workspace>) -> AnyElement {
    let chat = chat.clone();
    let owner = cx.weak_entity();
    let title = chat.title.clone().filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "未命名会话".into());
    div()
        .id(("session-context", chat.id as usize))
        .group("conversation-row")
        .relative()
        .child(button.tooltip(move |w, cx| Tooltip::new(title.clone()).build(w, cx)))
        .child(hover_actions(&chat,cx))
        .context_menu(move |menu, w, cx| menu_for(menu, (&owner, &chat), (w, cx)))
        .into_any_element()
}
fn hover_actions(chat:&Conversation,cx:&Context<Workspace>)->impl IntoElement{
    let c=crate::appearance::Colors::get(cx);
    let pin=if chat.pinned_at.is_some(){("取消置顶",IconName::PinOff,"pin")}else{("置顶",IconName::Pin,"pin")};
    let status=if chat.status=="completed"{("重新打开",IconName::CircleCheck,"in_progress")}
        else{("标记完成",IconName::CircleCheck,"completed")};
    let mut actions=gpui_kit::component::h_flex().id(("chat-hover",chat.id as usize))
        .absolute().top(px(4.)).right(px(6.)).gap(px(1.)).rounded_md()
        .bg(c.muted)
        .invisible().group_hover("conversation-row",|v|v.visible());
    for (label,icon,op) in [pin,status]{
        let entry=chat.clone();
        actions=actions.child(Button::new((op,chat.id as usize)).tab_stop(false)
            .accessibility_label(format!("{label}：{}",chat.title.as_deref().unwrap_or("未命名会话")))
            .tooltip(move |w,cx|Tooltip::new(label).build(w,cx))
            .flex().items_center().justify_end().size_6().rounded_md().text_color(c.muted_fg)
            .hover(move |v| v.text_color(c.foreground))
            .active(move |v| v.text_color(c.primary_text()))
            .child(Icon::from(icon).size(px(crate::sidebar_controls::TREE_ICON)))
            .on_click(cx.listener(move|s,_,w,cx|{
                cx.stop_propagation();
                s.session_menu_action(&entry,op,w,cx);
            })));
    }
    actions
}
fn menu_for(
    menu: PopupMenu,
    (owner, chat): (&WeakEntity<Workspace>, &Conversation),
    (w, cx): (&mut Window, &mut Context<PopupMenu>),
) -> PopupMenu {
    let item = |label, icon, op| entry((label, icon, op), owner, chat);
    let pin = chat.pinned_at.is_some();
    let favorite = is_favorite(chat, cx);
    let menu = menu
        .min_w(px(224.))
        .scrollable(true)
        .label(chat.title.clone().unwrap_or_else(|| "未命名会话".into()))
        .item(item(
            if pin { "取消置顶" } else { "置顶会话" },
            IconName::ArrowUpToLine,
            "pin",
        ))
        .item(item(
            if favorite {
                "取消收藏"
            } else {
                "收藏会话"
            },
            IconName::Star,
            "favorite",
        ))
        .item(item("重命名", IconName::Pencil, "rename"))
        .separator()
        .item(item("查找消息", IconName::Search, "search"));
    let submenu = |menu: PopupMenu,
                   label: &'static str,
                   icon: IconName,
                   options: &'static [(&'static str, &'static str)],
                   w: &mut Window,
                   cx: &mut Context<PopupMenu>| {
        let owner = owner.clone();
        let chat = chat.clone();
        menu.submenu_with_icon(
            Some(Icon::from(icon)),
            label,
            w,
            cx,
            move |mut sub, _, _| {
                for &(label, op) in options {
                    sub = sub
                        .item(entry((label, icon, op), &owner, &chat).checked(chat.status == op));
                }
                sub
            },
        )
    };
    let menu = submenu(
        menu,
        "复制",
        IconName::Copy,
        &[("复制标题", "copy-title"), ("复制内容", "copy-content")],
        w,
        cx,
    );
    let menu = submenu(
        menu,
        "导出会话",
        IconName::Download,
        &[("Markdown", "markdown"), ("HTML", "html")],
        w,
        cx,
    );
    let menu = submenu(
        menu.separator(),
        "更改状态",
        IconName::ListChecks,
        &[
            ("进行中", "in_progress"),
            ("待复查", "pending_review"),
            ("已完成", "completed"),
            ("已取消", "cancelled"),
        ],
        w,
        cx,
    );
    menu.item(item("加入自动化任务", IconName::Workflow, "automation"))
        .item(item("查看会话详情", IconName::FileText, "details"))
        .separator()
        .item(item("删除会话", IconName::Trash, "delete"))
}
fn entry(
    (label, icon, op): (&'static str, IconName, &'static str),
    owner: &WeakEntity<Workspace>,
    chat: &Conversation,
) -> PopupMenuItem {
    let owner = owner.clone();
    let chat = chat.clone();
    PopupMenuItem::new(label)
        .icon(Icon::from(icon))
        .on_click(move |_, w, cx| {
            let owner = owner.clone();
            let chat = chat.clone();
            w.defer(cx, move |w, cx| {
                let _ = owner.update(cx, |s, cx| s.session_menu_action(&chat, op, w, cx));
            });
        })
}
impl Workspace {
    fn session_menu_action(
        &mut self,
        chat: &Conversation,
        op: &'static str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = chat.id;
        let (command, args) = match op {
            "pin" => (
                "update_conversation_pinned",
                json!({"conversationId":id,"pinned":chat.pinned_at.is_none()}),
            ),
            "in_progress" | "pending_review" | "completed" | "cancelled" => (
                "update_conversation_status",
                json!({"conversationId":id,"status":op}),
            ),
            "details" => {
                self.show_session_details(chat, w, cx);
                return;
            }
            "copy-title" => {
                cx.write_to_clipboard(ClipboardItem::new_string(
                    chat.title.clone().unwrap_or_else(|| "未命名会话".into()),
                ));
                return;
            }
            "favorite" => {
                if let Err(e) = toggle_favorite(chat, cx) {
                    eprintln!("保存会话 {id} 收藏失败：{e}");
                    self.status = e;
                }
                cx.notify();
                return;
            }
            _ => {
                self.native_session_action(id, op, w, cx);
                return;
            }
        };
        self.run(
            cx,
            move |api| api.call::<Value>(command, args),
            |s, result, cx| match result {
                Ok(_) => s.refresh_sidebar(cx),
                Err(e) => s.status = e,
            },
        );
    }
}
