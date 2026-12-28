use super::*;
impl Render for Document {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Body::Browser(web) = &self.body {
            if !web.read(cx).visible() {
                web.update(cx, |web, _| web.show());
            }
        }
        if let PreviewOwner::Case { image_source, .. } = &self.owner {
            return self.case_body(image_source.as_ref(), cx);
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
                close_control("library-preview-x", "关闭预览", cx)
                    .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
            )
            .into_any_element()
    }
}

impl Document {
    fn case_body(&self, source: Option<&CaseAction>, cx: &Context<Self>) -> AnyElement {
        let Some(open) = source else { return self.body(cx) };
        let image = match &self.body {
            Body::Pixels(image) => img(image.clone()),
            Body::Image(path, cache) => img(path.clone()).image_cache(cache),
            Body::Error(_) => {
                let open = open.clone();
                return v_flex().p_4().gap_2().items_start()
                    .child(self.body(cx))
                    .child(action_button("case-image-source", "打开或下载原文件", 0, cx)
                        .on_click(move |_, w, cx| open(w, cx)))
                    .into_any_element();
            }
            _ => return self.body(cx),
        };
        // 按案例正文宽度保持原图比例，长图在详情区滚动阅读。
        v_flex().id("case-image-scroll").size_full().overflow_y_scroll()
            .child(image.w_full().h_auto().flex_shrink_0().object_fit(ObjectFit::Contain))
            .into_any_element()
    }

    fn heading(&self, cx: &App) -> Div {
        let c = Colors::get(cx);
        let name = field(&self.file, "fileName").to_owned();
        let hint = name.clone();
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
                    .id("library-preview-name")
                    .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
                    .text_sm()
                    .text_color(c.muted_fg)
                    .truncate()
                    .pr_10()
                    .child(text(name)),
            )
    }
    pub(super) fn body(&self, cx: &Context<Self>) -> AnyElement {
        let c = Colors::get(cx);
        match &self.body {
            Body::Loading => v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(crate::running_badge::spinner(px(20.), c.muted_fg, Duration::from_secs(1)))
                .child(text("正在加载文档…"))
                .into_any_element(),
            Body::Error(error) => h_flex()
                .p_4()
                .gap_3()
                .child(div().flex_1().child(text(error.clone())))
                .child(
                    action_button("library-preview-retry-inline", self.retry_label(), 0, cx)
                        .on_click(cx.listener(|s, _, w, cx| s.retry(w, cx))),
                )
                .into_any_element(),
            Body::Pixels(image) => div()
                .size_full()
                .p_6()
                .bg(c.muted.opacity(0.2))
                .child(img(image.clone()).size_full().object_fit(ObjectFit::Contain))
                .into_any_element(),
            Body::Image(path, cache) => div()
                .size_full()
                .p_6()
                .bg(c.muted.opacity(0.2))
                .child(img(path.clone()).image_cache(cache).size_full().object_fit(ObjectFit::Contain))
                .into_any_element(),
            #[cfg(target_os = "windows")]
            Body::Pdf(pdf) => pdf.clone().into_any_element(),
            Body::Artwork(view) => view.clone().into_any_element(),
            Body::Text(preview) => preview.element(),
            Body::Browser(web) => self.browser_body(web, cx).into_any_element(),
        }
    }
    fn retry_label(&self) -> &'static str {
        if file_url(&self.file).is_none() { "刷新" } else { "重试" }
    }
    fn footer(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        crate::dialog_controls::Metrics::new(1., cx)
            .footer(w)
            .flex_shrink_0()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(c.border)
            .child(
                action_button("library-preview-retry", self.retry_label(), 0, cx)
                    .on_click(cx.listener(|s, _, w, cx| s.retry(w, cx))),
            )
            .child(
                action_button("library-preview-close", "关闭", 1, cx)
                    .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
            )
    }
}
