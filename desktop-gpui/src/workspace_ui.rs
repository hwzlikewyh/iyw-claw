use crate::workspace::Workspace;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex, v_flex, ActiveTheme, Disableable,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

impl Workspace {
    pub fn body(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.history.is_empty() && self.tail.is_empty();
        if empty && self.selected.is_none() {
            return v_flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(self.tab_strip(cx))
                .child(self.welcome(window, cx))
                .into_any_element();
        }
        let log = self.message_list(window, cx);
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(self.tab_strip(cx))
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
            .child(self.pending_rows(window, cx))
            .child(
                h_flex().w_full().justify_center().child(
                    div()
                        .w_full()
                        .max_w(rems(56.))
                        .px_4()
                        .child(self.chat_status_view(cx)),
                ),
            )
            .child(self.composer(window, cx))
            .into_any_element()
    }

    pub(super) fn send_control(&self, cx: &mut Context<Self>) -> Button {
        let action = if self.busy || self.streaming {
            Button::new("stop")
                .primary()
                .accessibility_label("停止生成")
                .tooltip("停止生成")
                .icon(crate::sidebar_controls::icon(
                    include_bytes!("../assets/chat/Stop.svg"),
                    14.,
                ))
                .on_click(cx.listener(|s, _, _, cx| s.cancel(cx)))
        } else {
            Button::new("send")
                .primary()
                .accessibility_label("发送")
                .tooltip("发送")
                .icon(crate::sidebar_controls::icon(
                    include_bytes!("../assets/chat/Send.svg"),
                    16.,
                ))
                .disabled(
                    self.pending
                        || self.uploading
                        || self.controls.saving.is_some()
                        || !self.can_send_draft,
                )
                .on_click(cx.listener(|s, _, w, cx| s.send(w, cx)))
        };
        let primary = crate::appearance::Colors::get(cx).primary;
        action
            .size(rems(2.))
            .rounded_full()
            .bg(primary)
            .text_color(cx.theme().primary_foreground)
            .hover(move |style| style.bg(primary.opacity(0.8)))
    }

    fn composer(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::appearance::Colors::get(cx);
        let actions = self.composer_toolbar(window, cx).px_2().pb_2();
        let focused = self.draft.read(cx).focus_handle(cx).is_focused(window);
        let mut panel = v_flex()
            .bg(colors.background)
            .min_w_0()
            .relative()
            .w_full()
            .min_h(rems(6.))
            .border_1()
            .rounded(rems(0.875))
            .border_color(if focused {
                cx.theme().ring.opacity(0.65)
            } else {
                cx.theme().input
            })
            .when(focused, |p| {
                p.shadow(vec![BoxShadow::new(
                    px(0.),
                    px(0.),
                    cx.theme().ring.opacity(0.3),
                )
                .spread_radius(px(1.))])
            });
        if self.draw_activity_border {
            let runner = window.use_keyed_state("composer-activity", cx, |window, cx| {
                crate::activity_border::ActivityBorder::new(window, cx)
            });
            panel = panel.child(runner);
        }
        if self.picking_agent {
            panel = panel.child(self.agent_picker(cx));
        }
        h_flex()
            .w_full()
            .flex_shrink_0()
            .justify_center()
            .pb_1()
            .child(
                div().w_full().max_w(rems(56.)).px_4().child(
                    panel
                        .child(self.composer_field(false, window, cx))
                        .child(actions),
                ),
            )
    }

    pub(super) fn agent_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = h_flex().flex_wrap().gap_1();
        for (index, agent) in self.agents.iter().enumerate() {
            let id = agent.agent_type.clone();
            list = list.child(
                Button::new(("agent", index))
                    .outline()
                    .label(agent.name.clone())
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if this.busy || this.pending {
                            return;
                        }
                        if this.selected.as_ref().is_some_and(|s| s.agent_type != id) {
                            if !this.register_tab(None, cx) {
                                return;
                            }
                            this.restore_draft(w, cx);
                        }
                        this.agent = id.clone();
                        this.load_models(false, cx);
                        this.picking_agent = false;
                        cx.notify();
                    })),
            );
        }
        list
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::appearance::Preferences::selected(cx).apply_zoom(window);
        self.sync_aux_scope(window, cx);
        let mut main = h_flex()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.sidebar(window, cx));
        main = if let Some((title, panel)) = &self.page_view {
            main.child(self.web_panel(title, panel, cx))
        } else {
            main.child(self.body(window, cx))
        };
        if let Some(preview) = &self.preview {
            main = main.child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .border_l_1()
                    .border_color(cx.theme().border)
                    .child(
                        h_flex()
                            .p_2()
                            .child(div().flex_1().child(preview.title.clone()))
                            .child(Button::new("close-preview").ghost().label("关闭").on_click(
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
        if let Some(panel) = &self.auxiliary {
            let narrow = window.viewport_size().width < px(768.);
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
            .key_context("NativeWorkspace")
            .on_action(
                cx.listener(|s, _: &crate::conversation_tools::ToggleAuxPanel, w, cx| {
                    s.toggle_aux(w, cx)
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
                if s.page_view.is_none() {
                    s.cycle_tab(true, w, cx);
                }
            }))
            .on_action(
                cx.listener(|s, _: &crate::workspace_tabs::PreviousTab, w, cx| {
                    if s.page_view.is_none() {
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
                cx.listener(|this, _: &crate::sidebar::ToggleSidebar, _, cx| {
                    this.toggle_sidebar(cx)
                }),
            )
            .on_action(
                cx.listener(|s, _: &crate::search::ToggleSearch, w, cx| s.search_dialog(w, cx)),
            )
            .child(self.chrome(cx))
            .child(main)
            .when(self.paint_account_menu(), |root| {
                root.child(self.account_menu(window, cx))
            })
            .children(self.native_dialogs.iter().cloned())
    }
}
