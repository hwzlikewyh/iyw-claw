use crate::workspace::Workspace;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub(crate) const RAIL_WIDTH: f32 = 52.;
const NARROW: f32 = 768.;
const DRAWER_WIDTH: f32 = 288.;
const DRAWER_OFFSET: f32 = 40.;
const DRAWER_SCRIM: f32 = 0.4;

pub(crate) fn narrow(w: &Window) -> bool {
    w.viewport_size().width < px(NARROW)
}

pub(crate) struct Drawer {
    focus: FocusHandle,
    previous: Option<FocusHandle>,
}

gpui_kit::actions!(workspace, [ToggleSidebar]);

impl Workspace {
    pub fn toggle_sidebar(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.panes.secondary || self.dialog_count > 0 {
            return;
        }
        if self.home.drawer.is_some() {
            return self.close_sidebar_drawer(w, cx);
        }
        if narrow(w) {
            let focus = cx.focus_handle();
            self.home.drawer = Some(Drawer { focus: focus.clone(), previous: w.focused(cx) });
            focus.focus(w, cx);
            self.show_web_layers(false, cx);
            cx.notify();
            return;
        }
        self.home.collapsed = !self.home.collapsed;
        self.save_sidebar();
        self.home.transition = Some(crate::motion::SidebarTransition::retarget(
            self.home.transition.as_ref(),
            self.home.collapsed,
        ));
        cx.notify();
    }

    pub(crate) fn close_sidebar_drawer(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(drawer) = self.home.drawer.take() else { return };
        if drawer.focus.contains_focused(w, cx) {
            if let Some(previous) = drawer.previous {
                previous.focus(w, cx);
            } else {
                w.blur(cx);
            }
        }
        self.show_web_layers(self.dialog_count == 0, cx);
        cx.notify();
    }

    pub(crate) fn sidebar_drawer(&self, w: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let open = self.home.drawer.is_some();
        let frame = crate::page_motion::drawer(open, narrow(w), w, cx);
        if !narrow(w) || !frame.should_render() {
            return None;
        }
        let overlay = div().absolute().inset_0().occlude()
            .bg(black().opacity(DRAWER_SCRIM * frame.progress))
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                s.close_sidebar_drawer(w, cx);
                cx.stop_propagation();
            }));
        let panel = div().id("workspace-sidebar-drawer")
            .absolute().top_0().bottom_0()
            .left(px(-DRAWER_OFFSET * (1. - frame.progress)))
            .w(px(DRAWER_WIDTH).min(w.viewport_size().width - px(DRAWER_OFFSET)))
            .opacity(frame.progress).occlude()
            .tab_group()
            .when_some(self.home.drawer.as_ref(), |v, drawer| v.track_focus(&drawer.focus))
            .on_key_down(cx.listener(|s, key: &KeyDownEvent, w, cx| {
                if key.keystroke.key == "escape" && s.dialog_count == 0 && !s.paint_account_menu() {
                    s.close_sidebar_drawer(w, cx);
                    cx.stop_propagation();
                }
            }))
            .child(self.sidebar_layer(false, w, cx))
            .child(div().absolute().right_3().top_3().child(
                crate::appearance::Colors::get(cx)
                    .button("close-drawer", "关闭导航", crate::sidebar_controls::icon(
                        include_bytes!("../assets/dialog/X.svg"), 16.,
                    ))
                    .on_click(cx.listener(|s, _, w, cx| s.close_sidebar_drawer(w, cx))),
            ))
            .when(!open, |v| v.child(div().absolute().inset_0().occlude()));
        Some(div().absolute().inset_0().child(overlay).child(panel))
    }

    pub(crate) fn begin_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project.clone()
            .filter(|p| p.kind != "chat" && !self.home.independent);
        self.begin_chat_in(project, window, cx);
    }

    pub(super) fn begin_chat_in(
        &mut self,
        project: Option<crate::service::Project>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending || self.busy || !self.register_tab(None, cx) {
            return;
        }
        self.close_sidebar_drawer(window, cx);
        let agent = self.selector_scope().0;
        self.restore_draft_in(Some((project, agent)), window, cx);
        self.preview.take();
        self.picking_agent = false;
        self.status.clear();
        self.draft.update(cx, |input, cx| input.focus(window, cx));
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
                .child(self.sidebar_layer(compact, window, cx));
            panel = panel.child(layer);
        }
        let toggle = self.sidebar_toggle(rail, cx);
        panel
            .child(div().absolute().right_3().top_3().child(toggle))
            .when(!rail && self.home.transition.is_none(), |p| {
                p.child(self.resize_edge(window, cx))
            })
            .into_any_element()
    }

    pub(crate) fn sidebar_toggle(&self, rail: bool, cx: &Context<Self>) -> gpui_kit::base::Button {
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
        crate::appearance::Colors::get(cx)
            .button(
                "sidebar-toggle",
                label,
                crate::sidebar_controls::icon(glyph, 14.),
            )
            .aria_expanded(!rail)
            .on_click(cx.listener(|s, _, w, cx| s.toggle_sidebar(w, cx)))
    }

    fn sidebar_layer(&self, rail: bool, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
            .tab_stop(self.home.drawer.is_some() || rail == self.home.collapsed)
            .on_click(cx.listener(|s, _, w, cx| s.begin_chat(w, cx)));
        let new = crate::control_motion::tint(
            new.shadow_sm(),
            colors.primary,
            colors.sidebar.blend(colors.primary.opacity(0.9)),
        );
        let project = colors
            .project_action(
                "project-add",
                "添加项目",
                controls::icon(crate::chrome::FOLDER_PLUS, 14.),
            )
            .tab_stop(self.home.drawer.is_some() || rail == self.home.collapsed)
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
                .child(crate::control_motion::tint(project, colors.field(), colors.muted))
        };
        v_flex()
            .size_full()
            .font(crate::dialog_controls::font())
            .line_height(relative(1.5))
            .bg(colors.sidebar)
            .text_color(colors.foreground)
            .child(title)
            .child(actions.flex_shrink_0())
            .child(self.navigation(rail, w, cx))
            .when(!rail, |s| s.child(self.project_list(cx)))
            .when(rail, |s| s.child(div().flex_1()))
            .child(self.account_bar(rail, cx))
            .into_any_element()
    }
}
