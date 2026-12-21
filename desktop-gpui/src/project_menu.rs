use crate::{service::Project, workspace::Workspace};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{
        button::{Button as MenuButton, ButtonVariants},
        h_flex,
        menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
        Icon, Sizable,
    },
    *,
};
#[path = "project_actions.rs"]
mod operations;

pub(super) fn actions(
    project: Project,
    owner: WeakEntity<Workspace>,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + Clone {
    move |menu, w, cx| {
        let create = action(
            ("新建会话", IconName::SquarePen),
            (&project, &owner),
            |s, p, w, cx| s.select_project(p, w, cx),
        );
        let import = action(
            ("导入本地会话", IconName::Download),
            (&project, &owner),
            |s, p, _, cx| s.import_project_sessions(p.id, cx),
        );
        let manage = action(
            ("会话管理…", IconName::ListChecks),
            (&project, &owner),
            |s, p, w, cx| s.manage_sessions_in(Some(p), w, cx),
        );
        let remove = action(
            ("从工作区移除", IconName::CircleX),
            (&project, &owner),
            |s, p, w, cx| s.remove_project_from_workspace(p, w, cx),
        );
        let target = project.clone();
        let workspace = owner.clone();
        let menu = menu
            .item(create)
            .item(import)
            .submenu_with_icon(
                Some(Icon::from(IconName::ExternalLink)),
                "打开于",
                w,
                cx,
                move |menu, _, _| {
                    menu.item(action(
                        ("文件资源管理器", IconName::FolderOpen),
                        (&target, &workspace),
                        |_, p, _, cx| cx.reveal_path(std::path::Path::new(&p.path)),
                    ))
                    .item(action(
                        ("内置终端", IconName::Terminal),
                        (&target, &workspace),
                        |s, p, w, cx| s.open_project_terminal(p, w, cx),
                    ))
                },
            )
            .separator()
            .item(manage);
        let target = project.clone();
        let workspace = owner.clone();
        let menu = menu.submenu_with_icon(
            Some(Icon::from(IconName::UserRound)),
            "设置默认智能体",
            w,
            cx,
            move |menu, _, cx| agent_menu(menu, &target, &workspace, cx),
        );
        let target = project.clone();
        let workspace = owner.clone();
        menu.submenu_with_icon(
            Some(Icon::from(IconName::Palette)),
            "修改颜色",
            w,
            cx,
            move |menu, _, cx| color_menu(menu, (&target, &workspace), cx),
        )
        .separator()
        .item(remove)
    }
}

fn action(
    (label, icon): (&str, IconName),
    (project, owner): (&Project, &WeakEntity<Workspace>),
    apply: fn(&mut Workspace, Project, &mut Window, &mut Context<Workspace>),
) -> PopupMenuItem {
    let project = project.clone();
    let owner = owner.clone();
    PopupMenuItem::new(label.to_owned())
        .icon(Icon::from(icon))
        .on_click(move |_, w, cx| {
            let (project, owner) = (project.clone(), owner.clone());
            w.defer(cx, move |w, cx| {
                let _ = owner.update(cx, |s, cx| apply(s, project, w, cx));
            });
        })
}

fn agent_menu(
    mut menu: PopupMenu,
    project: &Project,
    owner: &WeakEntity<Workspace>,
    cx: &App,
) -> PopupMenu {
    let agents = owner
        .upgrade()
        .map(|o| o.read(cx).agents.clone())
        .unwrap_or_default();
    menu = menu
        .item(setting(
            (
                "不设置（使用全局默认）",
                project.default_agent_type.is_none(),
            ),
            (project.id, owner),
            (
                "update_folder_default_agent",
                "defaultAgentType",
                serde_json::Value::Null,
            ),
        ))
        .separator();
    for agent in agents.iter().filter(|a| a.enabled) {
        menu = menu.item(setting(
            (
                &agent.name,
                project.default_agent_type.as_deref() == Some(&agent.agent_type),
            ),
            (project.id, owner),
            (
                "update_folder_default_agent",
                "defaultAgentType",
                serde_json::json!(agent.agent_type),
            ),
        ));
    }
    if let Some(agent) = agents
        .iter()
        .find(|a| !a.enabled && project.default_agent_type.as_deref() == Some(&a.agent_type))
    {
        menu = menu.item(
            PopupMenuItem::new(format!("{}（不可用）", agent.name))
                .checked(true)
                .disabled(true),
        );
    }
    menu
}

fn color_menu(
    mut menu: PopupMenu,
    (project, owner): (&Project, &WeakEntity<Workspace>),
    cx: &Context<PopupMenu>,
) -> PopupMenu {
    let current = operations::theme_name(project.color.as_deref());
    menu = menu
        .item(setting(
            ("跟随全局主题", current == "inherit"),
            (project.id, owner),
            ("update_folder_color", "color", serde_json::json!("inherit")),
        ))
        .separator();
    let (id, owner, current, popup) = (
        project.id,
        owner.clone(),
        current.to_owned(),
        cx.weak_entity(),
    );
    menu.item(PopupMenuItem::element(move |_, cx| {
        let colors = crate::appearance::Colors::get(cx);
        h_flex().flex_wrap().gap_1().w(px(136.)).p_1().children(
            crate::appearance_palette::PRESETS.iter().map(|&name| {
                let owner = owner.clone();
                let popup = popup.clone();
                Button::new(SharedString::from(format!("project-color-{name}")))
                    .accessibility_label(format!("项目颜色 {name}"))
                    .size(px(18.))
                    .rounded(px(4.))
                    .bg(crate::appearance_palette::Palette::get(name, false)
                        .token("primary", colors.primary))
                    .when(name == current, |b| {
                        b.border_2().border_color(colors.foreground)
                    })
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            s.save_project_setting(
                                (id, "update_folder_color"),
                                ("color", serde_json::json!(name)),
                                cx,
                            )
                        });
                        let _ = popup.update(cx, |_, cx| cx.emit(DismissEvent));
                    })
            }),
        )
    }))
}

fn setting(
    (label, checked): (&str, bool),
    (id, owner): (i32, &WeakEntity<Workspace>),
    (command, key, value): (&'static str, &'static str, serde_json::Value),
) -> PopupMenuItem {
    let owner = owner.clone();
    PopupMenuItem::new(label.to_owned())
        .checked(checked)
        .on_click(move |_, _, cx| {
            let value = value.clone();
            let _ = owner.update(cx, |s, cx| {
                s.save_project_setting((id, command), (key, value), cx)
            });
        })
}

pub(super) fn row(
    heading: Button,
    (project, owner): (Project, WeakEntity<Workspace>),
    menu: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + Clone + 'static,
) -> AnyElement {
    let id = project.id;
    let button = MenuButton::new(("project-more", id as usize))
        .ghost()
        .small()
        .size_6().px_0().rounded_md()
        .child(h_flex().w_full().justify_end()
            .child(Icon::from(IconName::Ellipsis).size(px(crate::sidebar_controls::TREE_ICON))))
        .accessibility_label(format!("更多选项：{}", project.name))
        .tooltip("更多选项")
        .dropdown_menu_with_anchor(Anchor::TopRight, menu.clone());
    let create = MenuButton::new(("project-new", id as usize))
        .ghost()
        .small()
        .size_6().px_0().rounded_md()
        .child(h_flex().w_full().justify_end()
            .child(Icon::from(IconName::SquarePen).size(px(crate::sidebar_controls::TREE_ICON))))
        .accessibility_label(format!("新建会话：{}", project.name))
        .tooltip("新建会话")
        .on_click(move |_, w, cx| {
            let _ = owner.update(cx, |s, cx| s.select_project(project.clone(), w, cx));
        });
    div()
        .id(("project-group", id as usize))
        .group("project-group")
        .relative()
        .w_full()
        .child(heading)
        .child(
            h_flex()
                .id(("project-more-focus", id as usize))
                .absolute()
                .right(px(6.))
                .top(px(4.))
                .opacity(0.)
                .group_hover("project-group", |s| s.opacity(1.))
                .in_focus(|s| s.opacity(1.))
                .child(button)
                .child(create),
        )
        .context_menu(menu)
        .into_any_element()
}

pub(crate) fn colors(project: &Project, cx: &App) -> crate::appearance::Colors {
    let mut colors = crate::appearance::Colors::get(cx);
    if let Some(name) = crate::appearance_palette::PRESETS
        .iter()
        .copied()
        .find(|s| *s == operations::theme_name(project.color.as_deref()))
    {
        colors.primary = crate::appearance_palette::Palette::get(name, colors.dark)
            .token("primary", colors.primary);
    }
    colors
}
