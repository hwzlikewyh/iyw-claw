use crate::{service::Conversation, workspace::Workspace};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex, v_flex, ActiveTheme, Disableable,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

impl Workspace {
    fn title(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self
            .selected
            .as_ref()
            .and_then(|s| s.title.as_deref())
            .unwrap_or("新会话");
        let project = self
            .project
            .as_ref()
            .map(|p| p.name.as_str())
            .unwrap_or("工作区");
        h_flex()
            .h(px(54.))
            .gap_3()
            .px_5()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!("{project}　/　{title}")),
            )
            .child(
                Button::new("files")
                    .ghost()
                    .label("文件预览")
                    .on_click(cx.listener(|this, _, w, cx| this.pick_file(w, cx))),
            )
    }

    pub fn body(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.history.is_empty() && self.tail.is_empty() && self.live_process.is_none();
        if empty && self.selected.is_none() {
            return v_flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(self.welcome(window, cx))
                .into_any_element();
        }
        let log = self.message_list(cx);
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(self.title(cx))
            .child(self.chat_status_view(cx))
            .child(log)
            .child(self.pending_rows(window, cx))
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
                .disabled(self.pending || !self.can_send_draft)
                .on_click(cx.listener(|s, _, w, cx| s.send(w, cx)))
        };
        let primary = crate::appearance::Colors::get(cx).primary;
        action
            .size(px(32.))
            .rounded_full()
            .bg(primary)
            .text_color(white())
            .hover(move |style| style.bg(primary.opacity(0.8)))
    }

    fn composer(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let key = self
            .selected
            .as_ref()
            .map(|s: &Conversation| s.agent_type.as_str())
            .unwrap_or(&self.agent);
        let agent = self
            .agents
            .iter()
            .find(|a| a.agent_type == key)
            .map(|a| a.name.as_str())
            .unwrap_or(key);
        let mut actions = h_flex()
            .gap_2()
            .child(self.quick_message_menu())
            .child(
                Button::new("agent")
                    .ghost()
                    .label(if agent.is_empty() {
                        "选择智能体".into()
                    } else {
                        format!("{agent} ▾")
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.picking_agent = !this.picking_agent;
                        cx.notify();
                    })),
            )
            .child(div().flex_1().min_w_0());
        let colors = crate::appearance::Colors::get(cx);
        let action = self.send_control(cx);
        actions = actions
            .child(action.size(px(32.)).rounded_full())
            .px_2()
            .pb_2();
        let focused = self.draft.read(cx).focus_handle(cx).is_focused(window);
        let mut panel = v_flex()
            .bg(colors.background)
            .min_w_0()
            .relative()
            .w_full()
            .gap_1()
            .border_1()
            .rounded(px(14.))
            .border_color(if focused {
                colors.primary.opacity(0.65)
            } else {
                colors.border
            })
            .when(focused, |p| {
                p.shadow(vec![BoxShadow::new(
                    px(0.),
                    px(0.),
                    colors.primary.opacity(0.2),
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
        h_flex().w_full().justify_center().pb_1().child(
            div().w_full().max_w(px(896.)).px_4().child(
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
                            this.clear_selection(w, cx);
                        }
                        this.agent = id.clone();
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
        v_flex()
            .size_full()
            .key_context("NativeWorkspace")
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
