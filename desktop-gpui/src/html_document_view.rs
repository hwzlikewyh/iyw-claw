use super::*;

impl HtmlDocument {
    fn entries(&self, source: &Source, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = Colors::get(cx);
        let rows = source.entries.iter().enumerate().map(|(index, entry)| {
            let path = entry.clone();
            let tooltip = path.clone();
            Button::new(("html-entry", index))
                .accessibility_label(path.clone())
                .tooltip(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(w, cx)
                })
                .w_full()
                .flex()
                .items_center()
                .rounded_md()
                .px_3()
                .py_2()
                .hover(move |v| v.bg(colors.muted))
                .child(div().flex_1().min_w_0().truncate().child(entry.clone()))
                .on_click(cx.listener(move |s, _, w, cx| s.mount(&path, w, cx)))
        });
        div()
            .id("html-entry-list")
            .w_full()
            .min_h_0()
            .max_w(rems(36.))
            .overflow_y_scroll()
            .children(rows)
    }

    fn web_content(&self, web: &Entity<WebView>, cx: &Context<Self>) -> Div {
        let Some(message) = self.notice else {
            return self.document_view(web);
        };
        let c = Colors::get(cx);
        let hide = crate::preview_zoom::action(
            (
                "close-reader-notice",
                "关闭提示",
                gpui_kit::assets::IconName::X,
            ),
            cx,
        )
        .on_click(cx.listener(|s, _, _, cx| {
            s.notice = None;
            cx.notify();
        }));
        let notice = gpui_kit::component::h_flex()
            .id("reader-notice")
            .role(Role::Status)
            .aria_label(message)
            .w_full()
            .flex_shrink_0()
            .gap_2()
            .pl_3()
            .pr_1()
            .text_xs()
            .text_color(c.muted_fg)
            .bg(c.muted.opacity(0.32))
            .border_b_1()
            .border_color(c.border)
            .child(div().flex_1().min_w_0().child(text(message)))
            .child(hide);
        v_flex()
            .size_full()
            .min_h_0()
            .child(notice)
            .child(div().flex_1().min_h_0().child(self.document_view(web)))
    }

    fn document_view(&self, web: &Entity<WebView>) -> Div {
        div().size_full().child(
            div()
                .id("html-preview-content")
                .role(Role::Document)
                .aria_label(if self.ready {
                    "HTML 文档"
                } else {
                    "正在加载 HTML 文档"
                })
                .relative()
                .size_full()
                .child(web.clone())
                .child(corners::clip(
                    web.clone(),
                    corners::Corners::Bottom(self.bottom_radius),
                    (self.clip_stamp.clone(), Some(self.occlusion.clone())),
                )),
        )
    }
}

impl Render for HtmlDocument {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.shown() {
            return div().size_full();
        }
        if let Some(state) = &self.reading {
            return state.viewport((self.generation, self.resume.is_some()), cx);
        }
        if let Some(web) = self
            .web
            .as_ref()
            .filter(|_| !self.awaiting_layout && self.reveal.is_none())
        {
            return self.web_content(web, cx);
        }
        let body = v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .p_6()
            .text_sm()
            .text_color(Colors::get(cx).muted_fg);
        if let Some(error) = &self.error {
            if self.prefer_reading {
                return body
                    .child(text(error.clone()))
                    .child(self.original_action(cx));
            }
            return body.child(text(error.clone())).child(
                Button::new("reload-html")
                    .accessibility_label("重新加载 HTML")
                    .child(text("重新加载"))
                    .on_click(cx.listener(|s, _, w, cx| s.load(w, cx))),
            );
        }
        if let Some(source) = self
            .source
            .as_ref()
            .filter(|s| self.entry.is_none() && s.entries.len() > 1)
        {
            return body
                .child(text("选择要预览的 HTML 文件"))
                .child(self.entries(source, cx));
        }
        self.loading(cx)
    }
}
