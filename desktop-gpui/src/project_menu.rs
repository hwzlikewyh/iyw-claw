use crate::{service::Project, workspace::Workspace};
use gpui_kit::{
    base::Button,
    component::{
        button::{Button as MenuButton, ButtonVariants},
        menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
        IconName, Sizable,
    },
    *,
};

pub(super) fn actions(
    project: Project,
    owner: WeakEntity<Workspace>,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + Clone {
    move |menu, _, _| {
        let target = project.clone();
        let workspace = owner.clone();
        let create = PopupMenuItem::new("新建会话").on_click(move |_, w, cx| {
            let _ = workspace.update(cx, |s, cx| s.select_project(target.clone(), w, cx));
        });
        let target = project.clone();
        let workspace = owner.clone();
        let manage = PopupMenuItem::new("会话管理…").on_click(move |_, w, cx| {
            let target = target.clone();
            let workspace = workspace.clone();
            w.defer(cx, move |w, cx| {
                let _ = workspace.update(cx, |s, cx| s.manage_sessions_in(Some(target), w, cx));
            });
        });
        menu.item(create).separator().item(manage)
    }
}

pub(super) fn row(
    heading: Button,
    id: i32,
    menu: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + Clone + 'static,
) -> AnyElement {
    let button = MenuButton::new(("project-more", id as usize))
        .ghost()
        .small()
        .size(px(24.))
        .icon(IconName::Ellipsis)
        .accessibility_label("项目菜单")
        .tooltip("项目菜单")
        .dropdown_menu(menu.clone());
    div()
        .id(("project-group", id as usize))
        .group("project-group")
        .relative()
        .w_full()
        .child(heading)
        .child(
            div()
                .id(("project-more-focus", id as usize))
                .absolute()
                .right(px(6.))
                .top(px(4.))
                .opacity(0.)
                .group_hover("project-group", |s| s.opacity(1.))
                .in_focus(|s| s.opacity(1.))
                .child(button),
        )
        .context_menu(menu)
        .into_any_element()
}
