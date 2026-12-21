use super::*;

struct Standalone {
    article: Option<Reading>,
}

impl Content {
    pub(crate) const STATIC_LIMIT: u64 = READING_LIMIT;

    pub(crate) fn static_html(html: &str) -> Option<Self> {
        article(html, true)
    }

    pub(crate) fn mount_static(self, cx: &mut App) -> AnyView {
        cx.new(|cx| {
            cx.on_release(|s: &mut Standalone, cx| {
                if let Some(article) = s.article.take() {
                    article.release(cx);
                }
            })
            .detach();
            Standalone {
                article: Some(self.mount(cx)),
            }
        })
        .into()
    }
}

impl Render for Standalone {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.article
            .as_ref()
            .map(|article| article.viewport(w, cx))
            .unwrap_or_else(div)
    }
}
