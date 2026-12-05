use crate::sidebar_tree::{Row, Section};
use crate::{dialog_controls::text, sidebar_controls as controls, workspace::Workspace};
use gpui_kit::base::Button;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

impl Workspace {
    pub(super) fn project_list(&self, cx: &mut Context<Self>) -> Div {
        let colors = crate::appearance::Colors::get(cx);
        let folded = self.tree.folded.len() == 3;
        let fold_label = if folded {
            "展开所有分组"
        } else {
            "收起所有分组"
        };
        let fold_icon = if folded {
            include_bytes!("../assets/sidebar/ChevronsUpDown.svg").as_slice()
        } else {
            include_bytes!("../assets/sidebar/ChevronsDownUp.svg").as_slice()
        };
        let header = h_flex()
            .h(px(40.))
            .px(px(12.))
            .flex_shrink_0()
            .child(
                div()
                    .flex_1()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(text("会话")),
            )
            .child(
                h_flex()
                    .gap(px(4.))
                    .child(
                        colors
                            .button("group-fold", fold_label, controls::icon(fold_icon, 14.))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                if folded {
                                    s.tree.folded.clear();
                                    s.tree.closed_projects.clear();
                                } else {
                                    s.tree.folded =
                                        [Section::Projects, Section::Chats, Section::Pinned]
                                            .into_iter()
                                            .collect();
                                }
                                s.rebuild_tree();
                                cx.notify();
                            })),
                    )
                    .child(self.sidebar_filter(cx)),
            );
        let view = cx.weak_entity();
        let rows = uniform_list("sidebar-rows", self.tree.rows.len(), move |range, _, cx| {
            view.update(cx, |s, cx| {
                range
                    .filter_map(|index| {
                        s.tree
                            .rows
                            .get(index)
                            .copied()
                            .map(|row| s.tree_row(row, cx))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
        })
        .track_scroll(&self.tree.scroll)
        .h_full()
        .w_full();
        let locate = colors
            .button(
                "locate-session",
                "定位当前会话",
                controls::icon(include_bytes!("../assets/sidebar/Crosshair.svg"), 14.),
            )
            .size(px(32.))
            .border_1()
            .border_color(colors.border.opacity(0.8))
            .bg(colors.sidebar.opacity(0.95))
            .on_click(cx.listener(|s, _, _, cx| s.locate_session(cx)));
        v_flex().flex_1().min_h_0().child(header).child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .id("project-tree")
                        .h_full()
                        .px(px(6.))
                        .pb(px(6.))
                        .child(rows),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(12.))
                        .bottom(px(12.))
                        .child(locate),
                ),
        )
    }

    fn tree_row(&self, row: Row, cx: &Context<Self>) -> AnyElement {
        let c = crate::appearance::Colors::get(cx);
        match row {
            Row::Section(section) => {
                let folded = self.tree.folded.contains(&section);
                Button::new(section.name())
                    .accessibility_label(section.name())
                    .flex()
                    .items_center()
                    .justify_start()
                    .w_full()
                    .h(px(32.))
                    .px_2()
                    .gap(px(6.))
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(
                        controls::icon(include_bytes!("../assets/dialog/ChevronRight.svg"), 12.)
                            .transform(Transformation::rotate(percentage(if folded {
                                0.
                            } else {
                                0.25
                            }))),
                    )
                    .child(text(section.name()))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if !s.tree.folded.remove(&section) {
                            s.tree.folded.insert(section);
                        }
                        s.rebuild_tree();
                        cx.notify();
                    }))
                    .into_any_element()
            }
            Row::Project(index, count) => self.project_heading(&self.projects[index], count, cx),
            Row::Conversation(index) => {
                let entry = &self.sessions[index];
                crate::sidebar_session_menu::row(self.session_button(entry, cx), entry, cx)
            }
            Row::Empty(label) => div()
                .h(px(32.))
                .pl(px(28.))
                .py_1()
                .text_xs()
                .text_color(c.muted_fg)
                .child(text(label))
                .into_any_element(),
        }
    }

    fn project_heading(
        &self,
        project: &crate::service::Project,
        count: usize,
        cx: &Context<Self>,
    ) -> AnyElement {
        let colors = crate::project_menu::colors(project, cx);
        let current = project.clone();
        let scope = project.clone();
        let owner = cx.weak_entity();
        let active = !self.tree.closed_projects.contains(&project.id);
        let glyph = if active {
            include_bytes!("../assets/dialog/FolderOpen.svg").as_slice()
        } else {
            include_bytes!("../assets/dialog/Folder.svg").as_slice()
        };
        let heading =
            Button::new(("folder-row", project.id as usize))
                .accessibility_label(project.name.clone())
                .relative()
                .flex()
                .items_center()
                .justify_start()
                .h(px(32.))
                .w_full()
                .pl(px(28.))
                .pr(px(8.))
                .gap(px(8.))
                .rounded(px(10.))
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .child(
                    div().absolute().left(px(7.)).top(px(9.)).child(
                        controls::icon(glyph, 14.).text_color(colors.muted_fg.opacity(0.75)),
                    ),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(colors.foreground.opacity(0.85))
                        .child(text(project.name.clone())),
                )
                .when(count > 0, |s| {
                    s.child(
                        h_flex()
                            .h(px(15.))
                            .min_w(px(16.))
                            .px(px(4.))
                            .justify_center()
                            .rounded(px(5.))
                            .border_1()
                            .border_color(colors.border.opacity(0.6))
                            .bg(colors.muted.opacity(0.6))
                            .text_size(px(10.))
                            .line_height(relative(1.))
                            .text_color(colors.muted_fg)
                            .child(count.to_string()),
                    )
                })
                .hover(move |s| s.bg(colors.muted.opacity(0.55)))
                .on_click(cx.listener(move |s, _, _, cx| {
                    if !s.tree.closed_projects.remove(&current.id) {
                        s.tree.closed_projects.insert(current.id);
                    }
                    s.rebuild_tree();
                    cx.notify();
                }));
        let menu = crate::project_menu::actions(scope.clone(), owner.clone());
        crate::project_menu::row(heading.pr(px(58.)), (scope, owner), menu)
    }

    fn session_button(&self, item: &crate::service::Conversation, cx: &Context<Self>) -> Button {
        let colors = self.projects.iter().find(|p| p.id == item.folder_id)
            .map_or_else(|| crate::appearance::Colors::get(cx), |p| crate::project_menu::colors(p, cx));
        let entry = item.clone();
        let label = item
            .title
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "未命名会话".into());
        let running = if self.active(item.id) && self.connection.is_some() {
            self.streaming
        } else {
            item.status == "in_progress"
        };
        let favorite = crate::sidebar_session_menu::is_favorite(item, cx);
        Button::new(("chat", item.id as usize))
            .accessibility_label(if favorite {format!("{label}，已收藏")} else {label.clone()})
            .relative()
            .flex()
            .items_center()
            .h(px(32.))
            .w_full()
            .pl(px(28.))
            .pr(px(6.))
            .gap(px(4.))
            .text_size(px(13.))
            .line_height(relative(1.5))
            .text_color(colors.foreground)
            .rounded(px(10.))
            .when(self.active(item.id), |s| s.bg(colors.primary.opacity(0.08)))
            .hover(move |s| s.bg(colors.muted))
            .child(
                div()
                    .absolute()
                    .left(px(13.))
                    .top(px(-1.))
                    .bottom(px(-1.))
                    .w(px(2.))
                    .bg(colors.border),
            )
            .child(div().flex_1().min_w_0().truncate().child(text(label)))
            .when(favorite, |row| {
                row.child(gpui_kit::component::Icon::from(gpui_kit::assets::IconName::Star)
                    .size(px(12.)).flex_shrink_0()
                    .text_color(if colors.dark { rgb(0xfbbf24) } else { rgb(0xd97706) }))
            })
            .when(running, |s| {
                let color = if colors.dark { rgb(0xfbbf24) } else { rgb(0xd97706) };
                s.child(crate::running_badge::spinner(
                    px(14.), color.into(), crate::running_badge::SESSION_PERIOD,
                ))
            })
            .when(!running && item.status == "cancelled", |row| {
                row.child(
                    gpui_kit::component::Icon::from(gpui_kit::assets::IconName::CircleX)
                        .size(px(14.))
                        .text_color(colors.danger()),
                )
            })
            .when(
                !running && item.status != "cancelled" && !item.updated_at.is_empty(),
                |row| {
                    row.child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(11.5))
                            .text_color(colors.muted_fg)
                            .child(crate::relative_time::relative_time(&item.updated_at)),
                    )
                },
            )
            .on_click(cx.listener(move |s, _, w, cx| s.open_sidebar_session(entry.clone(), w, cx)))
    }
}
