use crate::sidebar_tree::{Row, Section};
use crate::{dialog_controls::text, sidebar_controls as controls, workspace::Workspace};
use gpui_kit::base::Button;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

impl Workspace {
    pub(super) fn project_list(&self, cx: &mut Context<Self>) -> Div {
        let colors = crate::appearance::Colors::get(cx);
        let folded = self.tree.folded.len() == 4;
        let fold_label = if folded { "展开所有分组" } else { "收起所有分组" };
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
                                    s.bots.folded.clear();
                                } else {
                                    s.tree.folded =
                                        [Section::Projects, Section::Chats, Section::Pinned, Section::Bots]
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
        let rows = uniform_list("sidebar-rows", self.tree.rows.len(), move |range, w, cx| {
            view.update(cx, |s, cx| {
                range
                    .filter_map(|index| {
                        s.tree
                            .rows
                            .get(index)
                            .copied()
                            .map(|row| s.tree_row(row, w, cx))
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
            .occlude()
            .size(px(32.))
            .border_1()
            .border_color(colors.border.opacity(0.8))
            .bg(colors.sidebar.opacity(0.95))
            .shadow_sm()
            .on_click(cx.listener(|s, _, w, cx| {
                cx.stop_propagation();
                s.locate_session(w, cx);
            }));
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

    fn tree_row(&self, row: Row, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = crate::appearance::Colors::get(cx);
        match row {
            Row::Section(section) => {
                let folded = self.tree.folded.contains(&section);
                let arrow = controls::fold_arrow((section.name().into(), folded), w, cx);
                let heading = c
                    .section_heading(section.name(), arrow)
                    .aria_expanded(!folded)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if !s.tree.folded.remove(&section) {
                            s.tree.folded.insert(section);
                        }
                        s.rebuild_tree();
                        cx.notify();
                    }));
                self.section_row(section, heading, cx)
            }
            Row::BotActions => self.bot_actions(cx),
            Row::BotGroup(i) => self.bot_group_row(i, w, cx),
            Row::BotTopic(i, j) => self.bot_topic_row((i, j), cx),
            Row::Project(index, count) => self.project_heading(&self.projects[index], count, cx),
            Row::Conversation(index) => {
                let entry = &self.sessions[index];
                crate::sidebar_session_menu::row(self.session_button(entry, cx), entry, cx)
            }
            Row::Empty(label) => div()
                .h(px(32.))
                .pl(px(controls::TREE_INDENT))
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
                .aria_expanded(active)
                .tooltip({
                    let title = project.name.clone();
                    move |w, cx| gpui_kit::component::tooltip::Tooltip::new(title.clone()).build(w, cx)
                })
                .relative()
                .flex()
                .items_center()
                .justify_start()
                .h(px(32.))
                .w_full()
                .pl(px(controls::TREE_INDENT))
                .pr(px(8.))
                .gap(px(8.))
                .rounded(px(10.))
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .child(
                    div().absolute().left(px((controls::TREE_INDENT - controls::TREE_ICON) / 2.)).top(px(9.)).child(
                        controls::icon(glyph, controls::TREE_ICON).text_color(colors.muted_fg.opacity(0.75)),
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
                .focus_visible(move |s| s.bg(colors.muted).text_color(colors.primary_text()))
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
        let id = item.id;
        let favorite = crate::sidebar_session_menu::is_favorite(item, cx);
        let selected = !self.bot_page_visible() && self.active(item.id);
        let open = self.tabs.order.contains(&Some(item.id));
        Button::new(("chat", item.id as usize))
            .accessibility_label(if favorite {format!("{label}，已收藏")} else {label.clone()})
            .selected(selected)
            .relative()
            .flex()
            .items_center()
            .h(px(32.))
            .w_full()
            .pl(px(controls::TREE_INDENT))
            .pr(px(6.))
            .gap(px(4.))
            .text_size(px(13.))
            .line_height(relative(1.5))
            .text_color(colors.foreground)
            .rounded(px(10.))
            .when(selected, |s| s.bg(cx.theme().sidebar_accent.opacity(0.8)).child(
                div().absolute().left_0().top(px(6.)).bottom(px(6.)).w(px(2.)).rounded_full().bg(colors.primary),
            ))
            .hover(move |s| s.bg(colors.muted))
            .focus_visible(move |s| s.bg(colors.muted).text_color(colors.primary_text()))
            .child(
                div()
                    .absolute()
                    .left(px(13.))
                    .top(px(-1.))
                    .bottom(px(-1.))
                    .w(px(2.))
                    .bg(colors.border),
            )
            .child(div().flex_1().min_w_0().truncate().when(open, |v| v.text_color(colors.primary)).child(text(label)))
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
                row.child(crate::turn_completion::unfinished_badge(id, colors.danger()))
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
