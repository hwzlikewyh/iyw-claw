use crate::{dialog_controls::text, sidebar_controls as controls, workspace::Workspace};
use gpui_kit::base::Button;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

impl Workspace {
    pub(super) fn project_list(&self, cx: &mut Context<Self>) -> Div {
        let colors = crate::appearance::Colors::get(cx);
        let fold_label = if self.home.groups_folded {
            "展开所有分组"
        } else {
            "收起所有分组"
        };
        let fold_icon = if self.home.groups_folded {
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
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.home.groups_folded = !s.home.groups_folded;
                                cx.notify();
                            })),
                    )
                    .child(self.sidebar_filter(cx)),
            );
        let mut list = Vec::new();
        let mut selected_index = None;
        let section =
            Button::new("project-section")
                .accessibility_label("项目")
                .flex()
                .items_center()
                .w_full()
                .h(px(28.))
                .px(px(8.))
                .gap(px(6.))
                .text_size(px(12.))
                .text_color(colors.muted_fg)
                .child(
                    controls::icon(include_bytes!("../assets/dialog/ChevronRight.svg"), 12.)
                        .transform(Transformation::rotate(percentage(
                            if self.home.groups_folded { 0. } else { 0.25 },
                        ))),
                )
                .child(text("项目"))
                .on_click(cx.listener(|s, _, _, cx| {
                    s.home.groups_folded = !s.home.groups_folded;
                    cx.notify();
                }));
        list.push(section.into_any_element());
        if !self.home.groups_folded {
            for project in &self.projects {
                list.push(self.project_heading(project, cx).into_any_element());
                if self.project.as_ref().is_some_and(|p| p.id == project.id) {
                    for item in &self.sessions {
                        if self.active(item.id) {
                            selected_index = Some(list.len());
                        }
                        list.push(self.session_button(item, cx).into_any_element());
                    }
                    if self.sessions.is_empty() {
                        list.push(
                            div()
                                .pl(px(28.))
                                .py(px(6.))
                                .text_size(px(12.))
                                .text_color(colors.muted_fg)
                                .child(text("暂无会话"))
                                .into_any_element(),
                        );
                    }
                }
            }
        }
        if self.cursor.is_some() {
            list.push(
                Button::new("more")
                    .accessibility_label("更多会话")
                    .h(px(32.))
                    .w_full()
                    .pl(px(28.))
                    .text_size(px(12.))
                    .child(text("更多会话"))
                    .on_click(cx.listener(|s, _, _, cx| s.more(true, cx)))
                    .into_any_element(),
            );
        }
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
            .on_click(cx.listener(move |s, _, _, cx| {
                if let Some(index) = selected_index {
                    s.home.sidebar_scroll.scroll_to_item(index);
                    cx.notify();
                }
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
                        .overflow_y_scroll()
                        .track_scroll(&self.home.sidebar_scroll)
                        .px(px(6.))
                        .pb(px(6.))
                        .children(list),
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

    fn project_heading(
        &self,
        project: &crate::service::Project,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = crate::appearance::Colors::get(cx);
        let current = project.clone();
        let scope = project.clone();
        let owner = cx.weak_entity();
        let active = self.project.as_ref().is_some_and(|p| p.id == project.id);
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
                .when(active, |s| {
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
                            .child(self.sessions.len().to_string()),
                    )
                })
                .hover(move |s| s.bg(colors.muted.opacity(0.55)))
                .on_click(cx.listener(move |s, _, w, cx| s.select_project(current.clone(), w, cx)));
        let menu = crate::project_menu::actions(scope, owner);
        crate::project_menu::row(heading, project.id, menu)
    }

    fn session_button(
        &self,
        item: &crate::service::Conversation,
        cx: &mut Context<Self>,
    ) -> Button {
        let colors = crate::appearance::Colors::get(cx);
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
        Button::new(("chat", item.id as usize))
            .accessibility_label(label.clone())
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
            .when(running, |s| {
                s.child(crate::running_badge::RunningBadge(self.badge_clock.clone()))
            })
            .on_click(cx.listener(move |s, _, w, cx| s.select(entry.clone(), w, cx)))
    }
}
