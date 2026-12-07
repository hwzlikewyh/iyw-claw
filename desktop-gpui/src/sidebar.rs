use crate::workspace::Workspace;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub(crate) const RAIL_WIDTH: f32 = 52.;
gpui_kit::actions!(workspace, [ToggleSidebar]);

impl Workspace {
    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.home.collapsed = !self.home.collapsed;
        self.save_sidebar();
        self.home.transition = Some(crate::motion::SidebarTransition::retarget(
            self.home.transition.as_ref(),
            self.home.collapsed,
        ));
        cx.notify();
    }
    pub(crate) fn begin_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.busy {
            return;
        }
        if !self.register_tab(None, cx) {
            return;
        }
        let project = self.project.clone()
            .filter(|p| p.kind != "chat" && !self.home.independent);
        let agent = self.selector_scope().0;
        self.restore_draft_in(Some((project, agent)), window, cx);
        self.preview.take();
        self.picking_agent = false;
        self.status.clear();
        self.load_home(cx);
        cx.notify();
    }

    pub fn sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = crate::appearance::Colors::get(cx);
        use crate::motion::{SidebarTransition, EXPANDED_OFFSET};
        let rail = self.home.collapsed;
        let animate = window.is_visible() && !cx.reduce_motion();
        let frame = SidebarTransition::sample(&mut self.home.transition, rail, animate);
        if self.home.transition.is_some() {
            window.request_animation_frame();
        }
        let width = RAIL_WIDTH + (self.home.shown_width(window) - RAIL_WIDTH) * frame.width;
        let mut panel = div()
            .relative()
            .overflow_hidden()
            .flex_shrink_0()
            .h_full()
            .w(px(width))
            .bg(colors.sidebar)
            .border_r_1()
            .border_color(colors.border.opacity(0.7));
        for compact in [!rail, rail] {
            let opacity = if compact { frame.rail } else { frame.expanded };
            if opacity <= 0.0 && compact != rail {
                continue;
            }
            if compact == rail && self.home.transition.is_some() {
                panel = panel.child(div().absolute().inset_0().occlude());
            }
            let x = if compact { 0. } else { -EXPANDED_OFFSET * (1. - frame.expanded) };
            let layer = div()
                .id(if compact {
                    "rail-layer"
                } else {
                    "expanded-layer"
                })
                .absolute()
                .left(px(x))
                .top_0()
                .h_full()
                .w(px(if compact {
                    RAIL_WIDTH - 1.0
                } else {
                    self.home.shown_width(window) - 1.0
                }))
                .opacity(opacity)
                .child(self.sidebar_layer(compact, cx));
            panel = panel.child(layer);
        }
        let label = if rail {
            "显示侧边栏"
        } else {
            "隐藏侧边栏"
        };
        let glyph = if rail {
            include_bytes!("../assets/sidebar/PanelRight.svg").as_slice()
        } else {
            include_bytes!("../assets/sidebar/PanelLeft.svg").as_slice()
        };
        let toggle = colors
            .button(
                "sidebar-toggle",
                label,
                crate::sidebar_controls::icon(glyph, 14.),
            )
            .on_click(cx.listener(|s, _, _, cx| s.toggle_sidebar(cx)));
        panel
            .child(div().absolute().right_3().top_3().child(toggle))
            .when(!rail && self.home.transition.is_none(), |p| {
                p.child(self.resize_edge(window, cx))
            })
            .into_any_element()
    }

    fn sidebar_layer(&self, rail: bool, cx: &mut Context<Self>) -> AnyElement {
        let colors = crate::appearance::Colors::get(cx);
        use crate::sidebar_controls as controls;
        let title = h_flex()
            .h(px(56.))
            .flex_shrink_0()
            .gap(px(8.))
            .pl(px(16.))
            .pr(px(48.))
            .when(!rail, |s| {
                s.child(
                    h_flex()
                        .size(px(28.))
                        .justify_center()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.background)
                        .child(controls::icon(
                            include_bytes!("../assets/dialog/Folder.svg"),
                            14.,
                        )),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(crate::dialog_controls::text("工作空间")),
                )
            });
        let new = colors
            .nav(
                "new",
                "新建会话",
                (controls::icon(crate::chrome::PEN, 14.), rail, true),
            )
            .tab_stop(rail == self.home.collapsed)
            .on_click(cx.listener(|s, _, w, cx| s.begin_chat(w, cx)));
        let project = colors
            .project_action(
                "project-add",
                "添加项目",
                controls::icon(crate::chrome::FOLDER_PLUS, 14.),
            )
            .tab_stop(rail == self.home.collapsed)
            .on_click(cx.listener(|s, _, w, cx| s.choose_folder(w, cx)));
        let actions = if rail {
            v_flex()
                .items_center().gap(px(8.)).py(px(8.))
                .child(new)
                .child(
                    colors.button("project-compact", "添加项目", controls::icon(crate::chrome::FOLDER_PLUS, 14.))
                        .size(px(36.)).border_1().border_color(colors.border)
                        .on_click(cx.listener(|s, _, w, cx| s.choose_folder(w, cx))),
                )
        } else {
            v_flex()
                .px(px(12.)).pt(px(4.)).pb(px(16.)).gap(px(8.))
                .child(new)
                .child(project.w_full().justify_start().px_3())
        };
        v_flex()
            .size_full()
            .font(crate::dialog_controls::font())
            .line_height(relative(1.5))
            .bg(colors.sidebar)
            .text_color(colors.foreground)
            .child(title)
            .child(actions.flex_shrink_0())
            .child(self.navigation(rail, cx))
            .when(!rail, |s| s.child(self.project_list(cx)))
            .when(rail, |s| s.child(div().flex_1()))
            .child(self.account_bar(rail, cx))
            .into_any_element()
    }
}
