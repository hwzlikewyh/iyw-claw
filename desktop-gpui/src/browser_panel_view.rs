use super::*;
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants},
        h_flex,
        input::Input,
        v_flex, ActiveTheme, Disableable, Icon, IconName, Sizable,
    },
    prelude::FluentBuilder,
};

impl Browser {
    fn tabs(&self, cx: &Context<Self>) -> Div {
        let mut tabs = h_flex().flex_1().min_w_0().gap_1();
        for (index, tab) in self.state.tabs.iter().enumerate() {
            let id = tab.id.clone();
            let close = id.clone();
            let name = if tab.title.is_empty() || tab.url == "about:blank" {
                "新标签页".to_owned()
            } else {
                tab.title.clone()
            };
            tabs = tabs.child(
                h_flex()
                    .min_w_0()
                    .child(
                        Button::new(("browser-tab", index))
                            .ghost()
                            .small()
                            .max_w(px(150.))
                            .label(name.clone())
                            .accessibility_label(name)
                            .when(Some(&id) == self.state.active.as_ref(), |b| {
                                b.bg(cx.theme().background)
                            })
                            .on_click(cx.listener(move |s, _, _, _| {
                                s.send(json!({"action":"activate","tab":id}))
                            })),
                    )
                    .child(
                        Button::new(("close-browser-tab", index))
                            .ghost()
                            .small()
                            .icon(IconName::Close)
                            .accessibility_label("关闭浏览器标签")
                            .on_click(cx.listener(move |s, _, _, _| {
                                s.send(json!({"action":"close","tab":close}))
                            })),
                    ),
            );
        }
        h_flex()
            .h(px(36.))
            .flex_shrink_0()
            .bg(cx.theme().muted.opacity(0.3))
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .id("browser-tabs")
                    .flex_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .child(tabs),
            )
            .child(
                Button::new("browser-new-tab")
                    .ghost()
                    .small()
                    .icon(IconName::Plus)
                    .tooltip("新建标签页")
                    .accessibility_label("新建浏览器标签页")
                    .on_click(cx.listener(|s, _, _, _| s.send(json!({"action":"create"})))),
            )
    }
    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let page = self.state.active.as_ref().and_then(|id| self.pages.get(id));
        let mut row = h_flex()
            .h(px(40.))
            .px_2()
            .gap_1()
            .flex_shrink_0()
            .border_b_1()
            .border_color(cx.theme().border);
        for (action, icon) in [
            ("后退", IconName::ArrowLeft),
            ("前进", IconName::ArrowRight),
            ("刷新", IconName::Redo),
        ] {
            let page = page.cloned();
            row = row.child(
                Button::new(action)
                    .ghost()
                    .small()
                    .icon(icon)
                    .accessibility_label(action)
                    .tooltip(action)
                    .disabled(page.is_none())
                    .on_click(cx.listener(move |b, _, _, cx| {
                        if let Some(p) = &page {
                            let result = p.update(cx, |v, _| match action {
                                "后退" => v.back().map_err(|e| e.to_string()),
                                "前进" => v.forward().map_err(|e| e.to_string()),
                                _ => v.raw().reload().map_err(|e| e.to_string()),
                            });
                            if let Err(e) = result {
                                b.error = Some(e);
                                cx.notify();
                            }
                        }
                    })),
            );
        }
        row.child(
            div()
                .flex_1()
                .min_w_0()
                .on_key_down(cx.listener(|b, e: &KeyDownEvent, w, cx| {
                    if e.keystroke.key == "escape" && !b.address.update(cx, |f, cx| f.marked_text_range(w, cx).is_some()) {
                        b.sync_address(w, cx);
                        cx.stop_propagation();
                    }
                }))
                .child(Input::new(&self.address).small().aria_label("浏览器地址")),
        )
        .child(
            Button::new("browser-find")
                .small().ghost().icon(IconName::Search)
                .accessibility_label("页内查找").tooltip("页内查找")
                .disabled(page.is_none())
                .on_click(cx.listener(|b, _, w, cx| b.toggle_find(w, cx))),
        )
        .child(
            Button::new("browser-settings")
                .small()
                .ghost()
                .icon(IconName::Settings)
                .tooltip("浏览器设置")
                .accessibility_label("浏览器设置")
                .on_click(cx.listener(|b, _, w, cx| {
                    let _ = b.owner.update(cx, |workspace, cx| {
                        workspace.open_settings_section("general", w, cx)
                    });
                })),
        )
        .child(
            Button::new("close-browser")
                .small()
                .ghost()
                .icon(IconName::Close)
                .accessibility_label("关闭浏览器")
                .tooltip("关闭浏览器")
                .on_click(cx.listener(|b, _, w, cx| {
                    b.set_open(false, w, cx);
                    let _ = b.owner.update(cx, |_, cx| cx.notify());
                })),
        )
    }
    fn content(&self, cx: &Context<Self>) -> Div {
        let area = v_flex().flex_1().min_h_0().min_w_0();
        if let Some(error) = &self.error {
            return area
                .items_center()
                .justify_center()
                .gap_2()
                .child(error.clone())
                .child(
                    Button::new("retry-browser")
                        .label("重试")
                        .on_click(cx.listener(|s, _, w, cx| {
                            if s.disconnected {
                                s.disconnected = false;
                                s.commands = Self::connect(s.api.clone(), s.events.clone(), cx);
                            } else {
                                s.navigate(s.address.read(cx).value().to_string(), w, cx);
                            }
                            s.error = None;
                            cx.notify();
                        })),
                );
        }
        if let Some(page) = self.state.active.as_ref().and_then(|id| self.pages.get(id)) {
            return area.child(page.clone());
        }
        area.items_center()
            .justify_center()
            .gap_4()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(Icon::new(IconName::Globe).size(px(40.)))
            .child(if self.pending.is_empty() {
                "输入网址或搜索，开始浏览"
            } else {
                "正在加载网页…"
            })
    }
}
impl Render for Browser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(self.tabs(cx))
            .child(self.toolbar(cx))
            .children(self.find.as_ref().map(|query| self.find_bar(query, cx)))
            .child(self.content(cx))
    }
}
