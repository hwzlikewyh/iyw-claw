use super::*;
use gpui_kit::base::Button;

impl Preview {
    pub(crate) fn html(
        (path, root): (PathBuf, Option<PathBuf>),
        w: &mut Window,
        cx: &mut App,
    ) -> Self {
        let title = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let document = HtmlDocument::open((path, root), w, cx);
        Self {
            title,
            body: Body::Web(document),
        }
    }

    pub(crate) fn html_document(&self) -> Option<&Entity<HtmlDocument>> {
        match &self.body {
            Body::Web(doc) => Some(doc),
            _ => None,
        }
    }

    pub(crate) fn document_title(&self, cx: &App) -> String {
        self.html_document()
            .and_then(|doc| doc.read(cx).title.clone())
            .unwrap_or_else(|| self.title.clone())
    }

    pub(super) fn reader_action(&self, cx: &App) -> Option<Button> {
        HtmlDocument::mode_action(self.html_document()?, cx)
    }
}
