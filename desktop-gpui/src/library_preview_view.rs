use super::*;
impl Render for Document {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Body::Browser(web) = &self.body {
            if !web.read(cx).visible() {
                web.update(cx, |web, _| web.show());
            }
        }
        if self.fullscreen {
            return self.fullscreen_view(w, cx).into_any_element();
        }
        let heading = self.heading(cx);
        let body = self.body(cx);
        let footer = self.footer(w, cx);
        v_flex()
            .relative()
            .w_full()
            .h((w.viewport_size().height - px(32.)).min(px(768.)))
            .min_h_0()
            .font(crate::dialog_controls::font())
            .child(heading)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(body)
                    .children(self.fullscreen_button(cx)),
            )
            .child(footer)
            .child(
                Button::new("library-preview-x")
                    .accessibility_label("关闭预览")
                    .absolute()
                    .top_4()
                    .right_4()
                    .size(px(32.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .child(crate::sidebar_controls::icon(
                        include_bytes!("../assets/dialog/X.svg"),
                        16.,
                    ))
                    .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
            )
            .into_any_element()
    }
}

impl Document {
    fn heading(&self, cx: &App) -> Div {
        let c = Colors::get(cx);
        v_flex()
            .px_4()
            .py_3()
            .gap(px(6.))
            .border_b_1()
            .border_color(c.border)
            .flex_shrink_0()
            .child(
                div()
                    .text_lg()
                    .line_height(px(28.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(text("查看文档")),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(c.muted_fg)
                    .truncate()
                    .pr_10()
                    .child(text(field(&self.file, "fileName").to_owned())),
            )
    }
    pub(super) fn body(&self, cx: &Context<Self>) -> AnyElement {
        let c = Colors::get(cx);
        match &self.body {
            Body::Loading => v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(text("正在加载文档…"))
                .into_any_element(),
            Body::Error(error) => h_flex()
                .p_4()
                .gap_3()
                .child(div().flex_1().child(text(error.clone())))
                .child(
                    action_button("library-preview-retry-inline", "重试", 0, cx)
                        .on_click(cx.listener(|s, _, w, cx| s.load(w, cx))),
                )
                .into_any_element(),
            Body::Image(path, cache) => div()
                .size_full()
                .p_6()
                .bg(c.muted.opacity(0.2))
                .child(img(path.clone()).image_cache(cache).size_full().object_fit(ObjectFit::Contain))
                .into_any_element(),
            #[cfg(target_os = "windows")]
            Body::Pdf(pdf) => pdf.clone().into_any_element(),
            Body::Text(preview) => preview.element(),
            Body::Browser(web) => self.browser_body(web, cx).into_any_element(),
        }
    }
    fn footer(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        crate::dialog_controls::Metrics(1.)
            .footer(w)
            .flex_shrink_0()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(c.border)
            .child(
                action_button("library-preview-retry", "重试", 0, cx)
                    .on_click(cx.listener(|s, _, w, cx| s.load(w, cx))),
            )
            .child(
                action_button("library-preview-close", "关闭", 1, cx)
                    .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
            )
    }
}
