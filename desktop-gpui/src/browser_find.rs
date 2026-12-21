use super::*;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
    ActiveTheme, IconName, Sizable,
};

impl Browser {
    pub(super) fn toggle_find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.find.take().is_some() {
            self.address.update(cx, |f, cx| f.focus(w, cx));
        } else {
            let field = cx.new(|cx| InputState::new(w, cx).placeholder("输入要查找的文字"));
            cx.subscribe_in(&field, w, |b, _, event, _, cx| {
                if let InputEvent::PressEnter { shift, .. } = event {
                    b.find_match(*shift, cx);
                }
            })
            .detach();
            field.update(cx, |f, cx| f.focus(w, cx));
            self.find = Some(field);
        }
        cx.notify();
    }

    fn run_page_script(&mut self, script: &str, cx: &mut Context<Self>) {
        let page = self.state.active.as_ref().and_then(|id| self.pages.get(id));
        if let Some(Err(error)) = page.map(|p| p.read(cx).raw().evaluate_script(script)) {
            self.error = Some(error.to_string());
            cx.notify();
        }
    }

    fn find_match(&mut self, backwards: bool, cx: &mut Context<Self>) {
        let Some(field) = &self.find else { return };
        let query = field.read(cx).value();
        if !query.is_empty() {
            if self.state.full {
                self.send(json!({"action":"find","tab":self.state.active,"text":query.as_str(),"backwards":backwards}));
                return;
            }
            let text = json!(query.as_str());
            self.run_page_script(&format!("window.find({text},false,{backwards},true)"), cx);
        }
    }

    #[cfg(windows)]
    fn inspect_page(&mut self, cx: &mut Context<Self>) {
        use wry::WebViewExtWindows;
        let Some(page) = self
            .state
            .active
            .as_ref()
            .and_then(|tab| self.pages.get(tab))
        else {
            return;
        };
        // 仅用户主动操作时打开当前网页的 WebView2 开发者工具。
        let web = page.read(cx).raw().webview();
        if unsafe { web.OpenDevToolsWindow() }.is_err() {
            self.tool_notice("当前页面无法打开开发者工具。", true, cx);
        }
    }

    pub(super) fn find_bar(&self, field: &Entity<InputState>, cx: &Context<Self>) -> Div {
        let mut row = h_flex()
            .h(px(36.))
            .px_2()
            .gap_1()
            .flex_shrink_0()
            .border_b_1()
            .border_color(cx.theme().border)
            .on_key_down(cx.listener(|b, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape"
                    && !b
                        .find
                        .as_ref()
                        .is_some_and(|q| q.update(cx, |f, cx| f.marked_text_range(w, cx).is_some()))
                {
                    b.toggle_find(w, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(field).small().aria_label("输入要查找的文字")),
            );
        for (label, icon, backwards) in [
            ("上一个匹配", IconName::ArrowUp, true),
            ("下一个匹配", IconName::ArrowDown, false),
        ] {
            row = row.child(
                Button::new(label)
                    .ghost()
                    .small()
                    .icon(icon)
                    .tooltip(label)
                    .accessibility_label(label)
                    .on_click(cx.listener(move |b, _, _, cx| b.find_match(backwards, cx))),
            );
        }
        self.find_controls(row, cx)
    }

    fn find_controls(&self, mut row: Div, cx: &Context<Self>) -> Div {
        #[cfg(windows)]
        if !self.state.full {
            row = row.child(
                Button::new("browser-devtools")
                    .ghost()
                    .small()
                    .icon(gpui_kit::assets::IconName::Bug)
                    .tooltip("开发者工具")
                    .accessibility_label("开发者工具")
                    .on_click(cx.listener(|b, _, _, cx| b.inspect_page(cx))),
            );
        }
        row.child(
            Button::new("stop-page")
                .ghost()
                .small()
                .icon(IconName::Square)
                .tooltip("停止加载")
                .accessibility_label("停止加载")
                .on_click(cx.listener(|b, _, _, cx| {
                    if b.state.full {
                        b.send(json!({"action":"stop","tab":b.state.active}));
                    } else {
                        b.run_page_script("window.stop()", cx);
                    }
                })),
        )
    }
}
