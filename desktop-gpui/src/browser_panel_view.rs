use super::*;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
    v_flex, ActiveTheme, Disableable, Icon, IconName, Sizable,
};
use gpui_kit::prelude::FluentBuilder;

impl Browser {
    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let page = self
            .current()
            .is_some_and(|t| self.state.full || self.pages.contains_key(&t.id) && !self.pending.contains_key(&t.id));
        self.history_buttons(page, cx)
            .child(self.address_field(cx))
            .when(self.state.page_tools, |row| row.child(self.page_menu(cx)))
            .when(self.state.transfers, |row| {
                let button = if self.host.detached() {
                    tool("将页签移回工作台", IconName::PanelLeft)
                } else {
                    tool("将页签移到新窗口", IconName::ExternalLink)
                };
                row.child(
                    button
                        .disabled(!self.can_move())
                        .on_click(cx.listener(|s, _, w, cx| s.toggle_window(w, cx))),
                )
            })
            .child(
                tool("页内查找", IconName::Search)
                    .disabled(!page)
                    .on_click(cx.listener(|b, _, w, cx| b.toggle_find(w, cx))),
            )
            .child(
                tool("浏览器设置", IconName::Settings).on_click(cx.listener(|b, _, w, cx| {
                    b.settings(w, cx);
                })),
            )
            .child(crate::browser_downloads::panel(
                self.download_items.clone(),
                cx.weak_entity(),
                cx,
            ))
            .child(
                tool("关闭浏览器", IconName::Close).on_click(cx.listener(|b, _, w, cx| {
                    if b.host.detached() {
                        if b.close_detached(w, cx) {
                            w.remove_window();
                        }
                        return;
                    }
                    b.set_open(false, w, cx);
                    let _ = b.owner.update(cx, |_, cx| cx.notify());
                })),
            )
    }

    fn history_buttons(&self, page: bool, cx: &Context<Self>) -> Div {
        let mut row = h_flex()
            .h(px(40.))
            .px_2()
            .gap_1()
            .flex_shrink_0()
            .border_b_1()
            .border_color(cx.theme().border);
        for (label, icon, command) in [
            ("后退", IconName::ArrowLeft, "back"),
            ("前进", IconName::ArrowRight, "forward"),
            ("刷新", IconName::RotateCw, "reload"),
        ] {
            row = row.child(
                tool(label, icon)
                    .disabled(!page)
                    .on_click(cx.listener(move |b, _, _, cx| b.history(command, cx))),
            );
        }
        row
    }

    fn history(&mut self, command: &str, cx: &mut Context<Self>) {
        let Some(id) = &self.state.active else { return };
        if self.state.full {
            self.send(json!({"action":command,"tab":id}));
        } else if let Some(page) = self.pages.get(id) {
            let result = page.update(cx, |v, _| match command {
                "back" => v.back().map_err(|e| e.to_string()),
                "forward" => v.forward().map_err(|e| e.to_string()),
                _ => v.raw().reload().map_err(|e| e.to_string()),
            });
            self.error = result.err();
            cx.notify();
        }
    }

    fn address_field(&self, cx: &Context<Self>) -> Div {
        let ring = cx.theme().ring.opacity(0.7);
        div()
            .track_focus(&self.address.read(cx).focus_handle(cx))
            .flex_1()
            .min_w_0()
            .on_key_down(cx.listener(|b, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape"
                    && !b
                        .address
                        .update(cx, |f, cx| f.marked_text_range(w, cx).is_some())
                {
                    b.sync_address(w, cx);
                    cx.stop_propagation();
                }
            }))
            .h_7()
            .rounded(px(9.))
            .bg(cx.theme().muted.opacity(0.55))
            .border_1()
            .border_color(cx.theme().border.opacity(0.45))
            .focus(move |v| v.border_color(ring))
            .child(
                Input::new(&self.address)
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .small()
                    .h_7()
                    .px_3()
                    .text_xs()
                    .aria_label("浏览器地址"),
            )
    }

    fn content(&self, cx: &Context<Self>) -> Div {
        let area = v_flex().flex_1().min_h_0().min_w_0();
        #[cfg(windows)]
        let area = self.track_page_bounds(area);
        if let Some(view) = self.staged_view(cx) {
            return area.child(view);
        }
        if self.host.outgoing.is_some() {
            return area
                .items_center()
                .justify_center()
                .text_sm()
                .child("正在移动页签…");
        }
        if let Some(error) = &self.error {
            return self.failure(area, error, cx);
        }
        if self.closing.is_some() && self.closing == self.state.active {
            return area
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("正在关闭网页…");
        }
        self.page_body(area, cx)
    }

    fn failure(&self, area: Div, error: &str, cx: &Context<Self>) -> Div {
        area.items_center()
            .justify_center()
            .gap_2()
            .child(error.to_owned())
            .child(
                Button::new("retry-browser")
                    .label("重试")
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.error = None;
                        if s.disconnected {
                            s.disconnected = false;
                            s.commands = Self::connect(
                                (s.api.clone(), s.host.detached()),
                                s.events.clone(),
                                cx,
                            );
                        } else if s.state.active.is_none() {
                            s.request_tab();
                        } else {
                            s.navigate(s.address.read(cx).value().to_string(), w, cx);
                        }
                        cx.notify();
                    })),
            )
    }

    fn page_body(&self, area: Div, cx: &Context<Self>) -> Div {
        if let Some(prompt) = &self.prompt {
            return area
                .relative()
                .children(self.surface.iter().cloned())
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .size_full()
                        .occlude()
                        .child(prompt.clone()),
                );
        }
        if let Some(tab) = self.current().filter(|t| t.url == "about:blank") {
            if self.pending.contains_key(&tab.id) || self.loading.contains(&tab.id) {
                return connecting(area, "正在加载网页", cx);
            }
            return start_page(area, cx);
        }
        if let Some(picker) = self.picker_view(cx) {
            return area.child(picker);
        }
        if let Some(backdrop) = self.menu_backdrop() {
            return area.child(backdrop);
        }
        if let Some(surface) = &self.surface {
            return area.child(surface.clone());
        }
        if let Some(page) = self.state.active.as_ref().and_then(|id| self.pages.get(id)) {
            return area.child(page.clone());
        }
        if self.pending.is_empty() && self.initialized {
            return start_page(area, cx);
        }
        connecting(area, "正在连接浏览器", cx)
    }
}

fn connecting(area: Div, message: &'static str, cx: &App) -> Div {
    let spinner = crate::running_badge::spinner(
        px(16.), cx.theme().primary, crate::running_badge::SESSION_PERIOD,
    );
    area.items_center()
        .justify_center()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(h_flex().id("browser-loading").role(Role::Status).aria_label(message)
            .gap_2().child(spinner).child(message))
}

fn tool(label: &'static str, icon: IconName) -> Button {
    Button::new(label)
        .ghost()
        .small()
        .size_7()
        .rounded(px(8.))
        .flex_shrink_0()
        .icon(Icon::new(icon).size(px(14.)))
        .accessibility_label(label)
        .tooltip(label)
}

fn start_page(area: Div, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    area.items_center()
        .justify_center()
        .px_6()
        .gap_5()
        .bg(cx.theme().background)
        .text_sm()
        .text_color(muted)
        .child(
            div()
                .relative()
                .size(px(44.))
                .child(
                    Icon::from(gpui_kit::assets::IconName::PanelsTopLeft)
                        .size(px(44.))
                        .text_color(muted.opacity(0.35)),
                )
                .child(
                    div()
                        .absolute()
                        .right(-px(4.))
                        .bottom(-px(4.))
                        .size(px(20.))
                        .bg(cx.theme().background)
                        .child(Icon::from(gpui_kit::assets::IconName::Earth).size(px(20.))),
                ),
        )
        .child(crate::dialog_controls::text("输入网址或搜索，开始浏览"))
}

impl Render for Browser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .when(self.host.detached(), |v| v.child(self.window_header(cx)))
            .child(self.tabs(cx))
            .child(self.toolbar(cx))
            .children(self.find.as_ref().map(|query| self.find_bar(query, cx)))
            .children(self.tool_feedback(cx))
            .child(self.content(cx))
    }
}
