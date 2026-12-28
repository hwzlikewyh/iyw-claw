use crate::workspace::Workspace;
use gpui_kit::component::{
    button::{Button, ButtonCustomVariant, ButtonVariants},
    h_flex, v_flex, ActiveTheme, Disableable,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

#[path="session_config_stale.rs"] pub(crate) mod stale;
impl Workspace {
    pub fn body(&self, opacity: f32, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.history.is_empty() && self.tail.is_empty();
        let main = v_flex().flex_1().min_w_0().min_h_0();
        let main = if empty && self.selected.is_none() {
            main.child(self.welcome(window,cx))
        } else {
            main.child(self.chat_column(window,cx))
        };
        let panel = self.side.visible_panel().filter(|_|self.side_eligible());
        let narrow = window.viewport_size().width < rems(52.).to_pixels(window.rem_size());
        let columns = h_flex().relative().flex_1().min_h_0().min_w_0().items_stretch()
            .child(main).children(panel.map(|panel|div().w(rems(20.)).max_w(relative(0.85))
                .flex_shrink_0().h_full().when(narrow,|p|p.absolute().right_0().top_0())
                .child(panel)));
        let columns = columns.children(self.collapsed_plugin_rail(window, cx));
        self.arrange_conversations(crate::page_motion::present(columns, opacity), cx)
    }

    fn chat_column(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let log = self.message_list(window, cx);
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(self.conversation_heading(cx))
            .children(self.stale_notice(cx))
            .when_some(self.controls.error.clone(), |view, error| {
                view.child(
                    div()
                        .px_4()
                        .text_xs()
                        .text_color(crate::appearance::Colors::get(cx).danger())
                        .child(error),
                )
            })
            .child(log)
            .children(self.share_footer(window, cx))
            .child(self.pending_rows(window, cx))
            .when(self.conversation_share.is_none(), |view| view.child(
                h_flex().w_full().justify_center().child(
                    div()
                        .w_full()
                        .max_w(rems(56.))
                        .px_4()
                        .child(self.chat_status_view(cx)),
                ),
            )
            .child(h_flex().w_full().justify_center().child(self.composer_activity.clone()))
            .child(self.composer(window, cx)))
    }

    pub(crate) fn send_style(button: Button, stopping: bool, cx: &App) -> Button {
        // 组件只接收一次指针样式，避免与 GPUI Kit 内部按钮的 hover 注册冲突。
        let (base, hover, ink) = if stopping {
            (rgb(0x7da6fb).into(), rgb(0x6f9af4).into(), white())
        } else {
            let color = crate::appearance::Colors::get(cx).primary;
            (color, color.opacity(0.8), cx.theme().primary_foreground)
        };
        let style = ButtonCustomVariant::new(cx).foreground(ink).hover(hover).active(hover);
        button.custom(style).bg(base).text_color(ink).size(rems(2.)).rounded_full()
    }

    pub(super) fn followup_send(&self,cx:&Context<Self>)->Button {
        Self::send_style(Button::new("send-followup"), false, cx).accessibility_label("回复时发送")
            .tooltip(crate::workspace_settings::shortcuts::send_hint(self.delivery.behavior.label(), cx))
            .disabled(self.send_blocked() || !self.can_send_draft)
            .icon(crate::sidebar_controls::icon(include_bytes!("../assets/chat/Send.svg"),16.))
            .on_click(cx.listener(|s,_,w,cx|s.send(w,cx)))
    }
    pub(super) fn send_control(&self, cx: &mut Context<Self>) -> Button {
        let active = self.streaming && !self.side.command;
        let disabled = !active && (self.send_blocked() || !self.can_send_draft);
        let action = if active {
            Button::new("stop")
                .accessibility_label("停止生成")
                .tooltip("停止生成")
                .icon(crate::sidebar_controls::icon(
                    include_bytes!("../assets/chat/Stop.svg"),
                    14.,
                ))
                .on_click(cx.listener(|s, _, _, cx| s.cancel(cx)))
        } else {
            let label = if self.side.command { "提问" } else { "发送" };
            Button::new("send")
                .accessibility_label(label)
                .tooltip(crate::workspace_settings::shortcuts::send_hint(label, cx))
                .icon(crate::sidebar_controls::icon(
                    include_bytes!("../assets/chat/Send.svg"),
                    16.,
                ))
                .disabled(disabled)
                .on_click(cx.listener(|s, _, w, cx| s.send(w, cx)))
        };
        Self::send_style(action, active, cx)
            .when(disabled, |button| button.opacity(0.5))
    }

    fn composer(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex().w_full().flex_shrink_0().justify_center().pb_1()
            .child(v_flex().w_full().max_w(rems(56.)).min_w_0().px_4()
                .child(self.bot_pending(window, cx))
                .child(self.conversation_bots(cx))
                .child(self.composer_panel(false, window, cx))
                .child(self.conversation_context(window, cx)))
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::appearance::Preferences::selected(cx).apply_zoom(window);
        self.sync_bots(cx);
        self.drive_staged(cx);
        self.prepare_side_panel(window, cx);
        self.show_new_artwork(window, cx);
        self.sync_aux_scope(window, cx);
        if self.page_view.is_some() && self.conversation_share.take().is_some() {
            self.show_web_layers(self.dialog_count == 0, cx);
        }
        let narrow = crate::sidebar::narrow(window);
        if !narrow && self.home.drawer.is_some() {
            self.close_sidebar_drawer(window, cx);
        }
        let mut main = h_flex().relative()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .when(!self.panes.secondary && !narrow, |m| m.child(self.sidebar(window, cx)));
        use crate::page_motion::WorkspacePage;
        let route = match &self.page_view {
            Some((_, crate::workspace_pages::Page::Native(view))) => WorkspacePage::Native(view.entity_id()),
            Some((_, crate::workspace_pages::Page::Bot(topic))) => WorkspacePage::Bot(*topic),
            Some(_) => WorkspacePage::Web,
            None => WorkspacePage::Chat(self.tab_id()),
        };
        let animate = route != WorkspacePage::Web && !cx.reduce_motion();
        let opacity = self.page_motion.sample(route, animate, window);
        main = if let Some((title, panel)) = &self.page_view {
            main.child(crate::page_motion::present(self.web_panel(title, panel, window, cx), opacity))
        } else {
            main.child(self.body(opacity, window, cx))
        };
        if let Some(panel) = self.preview.as_ref().and_then(|p| p.panel()) {
            let expanded = panel.read(cx).expanded || window.viewport_size().width < px(768.);
            let side = div().h_full().min_w_0().bg(cx.theme().background)
                .border_l_1().border_color(cx.theme().border).child(panel.clone());
            main = if expanded {
                main.relative().child(side.absolute().inset_0().occlude())
            } else {
                main.child(div().relative().w(px(5.)).h_full().flex_shrink_0().child(self.aux_edge(cx)))
                    .child(side.w(px(self.aux_width(window))).flex_shrink_0())
            };
        } else if let Some(preview) = &self.preview {
            main = main.child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .border_l_1()
                    .border_color(cx.theme().border)
                    .child(
                        h_flex()
                            .h_11().pl_4().pr_2().gap_2().flex_shrink_0()
                            .border_b_1().border_color(cx.theme().border)
                            .child(preview.heading(cx))
                            .child(crate::preview_zoom::action(
                                ("close-preview", "关闭预览", gpui_kit::assets::IconName::X), cx,
                            ).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.file_task.take();
                                    this.preview.take();
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(div().flex_1().min_h_0().child(preview.element())),
            );
        }
        if let Some(browser) = self.browser.as_ref().filter(|b| b.read(cx).opened()) {
            let surface = div()
                .h_full()
                .min_w_0()
                .bg(cx.theme().background)
                .border_l_1()
                .border_color(cx.theme().border)
                .child(browser.clone());
            main = if window.viewport_size().width < px(768.) {
                main.relative().child(surface.absolute().inset_0())
            } else {
                main.child(surface.flex_1())
            };
        }
        if let Some(panel) = self.auxiliary.as_ref().filter(|_| self.auxiliary_open) {
            let narrow = window.viewport_size().width < px(768.) || panel.read(cx).expanded;
            let surface = div()
                .h_full()
                .border_l_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(panel.clone());
            main = if narrow {
                main.relative().child(surface.absolute().inset_0())
            } else {
                main.child(
                    div()
                        .relative()
                        .w(px(5.))
                        .h_full()
                        .flex_shrink_0()
                        .child(self.aux_edge(cx)),
                )
                .child(surface.w(px(self.aux_width(window))).flex_shrink_0())
            };
        }
        v_flex()
            .size_full()
            .relative()
            .key_context("NativeWorkspace")
            .when(!self.native_dialogs.is_empty(), |root| root.capture_action(cx.listener(Self::dialog_escape)))
            .on_action(cx.listener(Self::user_shortcut))
            .on_action(
                cx.listener(|s, _: &crate::conversation_tools::ToggleAuxPanel, w, cx| {
                    if s.dialog_count == 0 { s.toggle_aux(w, cx); }
                }),
            )
            .on_action(
                cx.listener(|s, _: &crate::workspace_tabs::CloseTab, w, cx| {
                    if s.dialog_count == 0 && s.page_view.is_none() {
                        s.close_tab(s.tab_id(), w, cx);
                    }
                }),
            )
            .on_action(cx.listener(|s, _: &crate::workspace_tabs::NextTab, w, cx| {
                if s.dialog_count == 0 && s.page_view.is_none() {
                    s.cycle_tab(true, w, cx);
                }
            }))
            .on_action(
                cx.listener(|s, _: &crate::workspace_tabs::PreviousTab, w, cx| {
                    if s.dialog_count == 0 && s.page_view.is_none() {
                        s.cycle_tab(false, w, cx);
                    }
                }),
            )
            .on_action(
                cx.listener(|s, _: &crate::workspace_settings::OpenSettings, w, cx| {
                    if s.dialog_count == 0 {
                        s.settings(w, cx);
                    }
                }),
            )
            .on_action(
                cx.listener(|this, _: &crate::sidebar::ToggleSidebar, w, cx| {
                    this.toggle_sidebar(w, cx);
                }),
            )
            .on_action(
                cx.listener(|s, _: &crate::search::ToggleSearch, w, cx| s.search_dialog(w, cx)),
            )
            .when(!self.panes.secondary || self.panes.detached, |root| root.child(self.chrome(window, cx)))
            .child(main.children(self.sidebar_drawer(window, cx)))
            .when(self.paint_account_menu(), |root| {
                root.child(self.account_menu(window, cx))
            })
            .children(self.native_dialogs.iter().cloned())
            .children(self.title_popover_layer(window,cx))
            .children(self.share_overlay(cx))
    }
}
