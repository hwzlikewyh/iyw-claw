use super::*;

impl Preview {
    pub(super) fn open(&mut self, cx: &mut Context<Self>) {
        let url = if self.item.path.starts_with("https://") || self.item.path.starts_with("http://")
        {
            Ok(self.item.path.clone())
        } else {
            url::Url::from_file_path(&self.item.path)
                .map(|u| u.to_string())
                .map_err(|_| "文件地址无效".to_string())
        };
        match url {
            Ok(url) => cx.open_url(&url),
            Err(e) => self.error = Some(e),
        }
        cx.notify();
    }
    fn body(&self, cx: &Context<Self>) -> AnyElement {
        if let Some(body) = &self.body {
            return body.element();
        }
        if self.item.status == "available" && super::operations::image_artifact(&self.item) {
            return self.photo_view(cx);
        }
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .p_6()
            .gap_3()
            .child(text(self.item.display_name.clone()))
            .child(
                div()
                    .text_sm()
                    .child(text(if self.item.status != "available" {
                        "文件不可用，请检查原文件位置。"
                    } else {
                        "可下载文件，或使用默认应用打开。"
                    })),
            )
            .into_any_element()
    }
}

impl Preview {
    pub(super) fn layout(&self) -> DialogLayout {
        if self.fullscreen {
            DialogLayout::FileFullscreen
        } else if self.collection.is_some() {
            DialogLayout::ArtifactCollection
        } else if self.resource {
            DialogLayout::ConversationTools
        } else {
            DialogLayout::Artifact
        }
    }

    pub(super) fn replace_item(&mut self, item: Artifact, w: &mut Window, cx: &mut Context<Self>) {
        self.body = None;
        self.error = None;
        self.menu = None;
        self.item = item;
        let root = self
            .collection
            .as_ref()
            .and_then(|list| list.root.as_deref());
        self.body = FileContent::open((&self.item, Some(&self.api), root, false), w, cx);
        #[cfg(windows)]
        if let Some(FileContent::Html(doc)) = &self.body {
            crate::html_document::HtmlDocument::observe_header(doc, cx);
        }
        if let Some(body) = &self.body {
            body.set_radius(header::radius(self.resource, self.fullscreen), cx);
        }
        self.load_photo(cx);
        self.operations.update(cx, |s, cx| s.clear_feedback(cx));
        cx.notify();
    }

    fn panel_height(&self, w: &Window) -> Pixels {
        if self.fullscreen {
            w.viewport_size().height
        } else if self.collection.is_some() {
            Collection::height(w)
        } else {
            (w.viewport_size().height - px(32.)).min(px(if self.resource { 768. } else { 672. }))
        }
    }

    fn panel(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let navigation = self.image_navigation(cx);
        let feedback = self.operations.read(cx).feedback(cx);
        v_flex()
            .min_w_0()
            .flex_1()
            .h_full()
            .child(self.header(w, cx))
            .children(self.document_bar(cx))
            .when_some(self.error.clone(), |v, e| {
                v.child(div().p_3().text_color(c.danger()).child(text(e)))
            })
            .children(feedback)
            .children(navigation)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.body(cx))
                    .on_scroll(cx.listener(|s, e: &ScrollEvent, w, cx| s.photo_scroll(e, w, cx))),
            )
    }
}

impl Render for Preview {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let visible = self.collection.as_ref().is_none_or(|list| list.showing);
        h_flex()
            .relative()
            .h(self.panel_height(w))
            .w_full()
            .min_w_0()
            .items_stretch()
            .rounded(px(header::radius(self.resource, self.fullscreen)))
            .bg(c.background)
            .text_color(c.foreground)
            .children(self.list(w, cx))
            .when(visible, |v| v.child(self.panel(w, cx)))
            .child(Metrics::new(1., cx).close().top(px(8.)).right(px(8.)))
    }
}
