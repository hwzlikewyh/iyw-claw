use super::*;
use crate::{dialog_controls::Metrics, motion::DialogLayout, native_dialog::NativeDialog};
use gpui_kit::base::Button;
use std::{path::PathBuf, rc::Rc};
#[path = "reply_artifact_gallery.rs"]
mod gallery;
#[path = "reply_artifact_header.rs"]
mod header;
#[path = "reply_artifact_menu.rs"]
mod menu;
#[path="reply_artifact_design.rs"] mod design;
use crate::workspace_pages::artwork::Artwork;

enum FileContent {
    Artwork(Entity<Artwork>),
    Text(Entity<crate::native_text_preview::TextPreview>),
    #[cfg(target_os = "windows")]
    Pdf(Entity<crate::native_pdf::Pdf>),
    #[cfg(target_os = "windows")]
    Html(Entity<crate::html_document::HtmlDocument>),
}

impl FileContent {
    fn open(
        (item, api, project, reader): (
            &Artifact, Option<&crate::service::Service>, Option<&std::path::Path>, bool,
        ),
        w: &mut Window,
        cx: &mut App,
    ) -> Option<Self> {
        if let Some(source)=design::source(item){
            return Some(Self::Artwork(Artwork::open((api?,source),w,cx)));
        }
        if item.status != "available" || item.kind != "file" {
            return None;
        }
        let path = PathBuf::from(&item.path);
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let body = match extension.as_str() {
            #[cfg(target_os = "windows")]
            "pdf" => Self::Pdf(crate::native_pdf::Pdf::open(path, w, cx)),
            #[cfg(target_os = "windows")]
            "html" | "htm" | "zip" => Self::Html(crate::html_document::HtmlDocument::open_mode(
                (path, project.map(std::path::Path::to_owned), reader),
                w,
                cx,
            )),
            #[cfg(not(target_os = "windows"))]
            "pdf" | "html" | "htm" | "zip" => return None,
            "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "glb" | "gltf" | "png" | "jpg" | "jpeg"
            | "gif" | "webp" | "bmp" | "ico" | "svg" | "mp4" | "webm" | "mov" | "m4v" | "ogv" | "mkv"
            | "mp3" | "wav" | "ogg" | "m4a" | "aac" | "flac" | "opus" | "7z" | "rar" => return None,
            _ => {
                let root = project.filter(|root| path.starts_with(root)).or(path.parent())?;
                let relative = path.strip_prefix(root).ok()?;
                Self::Text(crate::native_text_preview::TextPreview::open(
                    (api?.clone(), root.to_owned(), relative.to_owned()),
                    w,
                    cx,
                ))
            }
        };
        body.set_radius(crate::motion::ARTIFACT_RADIUS, cx);
        Some(body)
    }

    fn element(&self) -> AnyElement {
        match self {
            Self::Artwork(view) => view.clone().into_any_element(),
            Self::Text(view) => view.clone().into_any_element(),
            #[cfg(target_os = "windows")]
            Self::Pdf(view) => view.clone().into_any_element(),
            #[cfg(target_os = "windows")]
            Self::Html(view) => view.clone().into_any_element(),
        }
    }
    fn set_radius(&self, radius: f32, cx: &mut App) {
        match self {
            #[cfg(target_os = "windows")]
            Self::Pdf(view) => view.update(cx, |s, cx| s.set_radius(radius, cx)),
            #[cfg(target_os = "windows")]
            Self::Html(view) => view.update(cx, |s, cx| s.set_radius(radius, cx)),
            Self::Artwork(view)=>view.update(cx,|s,cx|s.set_radius(radius,cx)),
            Self::Text(_) => {}
        }
    }
    fn set_occlusion(&self, bounds: Option<Bounds<Pixels>>, cx: &mut App) {
        match self {
            #[cfg(target_os = "windows")]
            Self::Html(view) => view.update(cx, |s, cx| s.set_occlusion(bounds, cx)),
            Self::Artwork(view)=>view.update(cx,|s,cx|s.exclude(bounds,cx)),
            _ => {}
        }
    }
}

struct Preview {
    item: Artifact,
    api: crate::service::Service,
    modal: Option<WeakEntity<NativeDialog>>,
    body: Option<FileContent>,
    error: Option<String>,
    fullscreen: bool,
    menu: Option<Entity<gpui_kit::component::menu::PopupMenu>>,
    operations: Entity<super::ArtifactOperations>,
    images: Vec<Artifact>,
    resource: bool,
    image_cache: Entity<RetainAllImageCache>,
}
impl Workspace {
    pub(super) fn open_reply_artifact(&mut self, item: Artifact, w: &mut Window, cx: &mut Context<Self>) {
        if !self.active(item.conversation_id) { return; }
        if let Some(source) = design::source(&item).filter(|_| self.dialog_count == 0 && self.page_view.is_none()) {
            return self.show_design_file(source, w, cx);
        }
        let root = self.project.as_ref().map(|p| PathBuf::from(&p.path));
        self.present_artifact((item, root, vec![], false, false), w, cx);
    }
    pub(crate) fn open_resource_artifact(
        &mut self,
        (item, folder, images, reader): (crate::search::Artifact, i32, Vec<Artifact>, bool),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self
            .projects
            .iter()
            .find(|p| p.id == folder)
            .map(|p| PathBuf::from(&p.path));
        self.present_artifact((item.into(), root, images, true, reader), w, cx);
    }
    fn present_artifact(
        &mut self,
        (item, root, images, resource, reader): (Artifact, Option<PathBuf>, Vec<Artifact>, bool, bool),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(api) = self.api.clone() else { return };
        let owner = cx.weak_entity();
        let operations = cx.new(|cx| super::ArtifactOperations::new(api.clone(), owner, cx));
        let root = root.as_deref();
        let body = FileContent::open((&item, self.api.as_ref(), root, reader), w, cx);
        let view = cx.new(|cx| {
            cx.observe(&operations, |_, _, cx| cx.notify()).detach();
            #[cfg(windows)]
            if let Some(FileContent::Html(doc)) = &body { cx.observe(doc, |_,_,cx|cx.notify()).detach(); }
            Preview {
                api,
                item,
                modal: None,
                body,
                error: None,
                fullscreen: false,
                menu: None,
                operations,
                images,
                resource,
                image_cache: RetainAllImageCache::new(cx),
            }
        });
        self.show_artifact_dialog(view, w, cx);
    }

    fn show_artifact_dialog(&mut self, view: Entity<Preview>, w: &mut Window, cx: &mut Context<Self>) {
        let resource = view.read(cx).resource;
        let body = view.clone();
        let guard = view.downgrade();
        let modal = self.open_native_dialog(
            (
                if resource {
                    DialogLayout::ConversationTools
                } else {
                    DialogLayout::Artifact
                },
                "成果预览",
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(move |cx| {
                    guard
                        .upgrade()
                        .is_none_or(|v| !v.read(cx).operations.read(cx).busy())
                }),
            ),
            w,
            cx,
        );
        view.update(cx, |v, cx| {
            v.operations.update(cx, |s, _| s.set_modal(modal.downgrade()));
            v.modal = Some(modal.downgrade());
        });
    }
}
impl Preview {
    fn open(&mut self, cx: &mut Context<Self>) {
        let url = if self.item.path.starts_with("https://") || self.item.path.starts_with("http://") {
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
    fn body(&self, height: Pixels) -> AnyElement {
        if let Some(body) = &self.body {
            return body.element();
        }
        if self.item.status == "available" && super::operations::image_artifact(&self.item) {
            return self.image_body(height);
        }
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .p_6()
            .gap_3()
            .child(text(self.item.display_name.clone()))
            .child(div().text_sm().child(text(if self.item.status != "available" {
                "文件不可用，请检查原文件位置。"
            } else {
                "可下载文件，或使用默认应用打开。"
            })))
            .into_any_element()
    }

    fn image_body(&self, height: Pixels) -> AnyElement {
        let picture = if self.item.kind == "url" {
            img(SharedString::from(self.item.path.clone()))
        } else {
            img(PathBuf::from(&self.item.path))
        };
        div()
            .w_full()
            .h(height)
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .overflow_hidden()
            .child(
                picture
                    .image_cache(&self.image_cache)
                    .id("artifact-preview-picture")
                    .min_h_0()
                    .min_w_0()
                    .max_w_full()
                    .h((height - px(32.)).max(px(1.)))
                    .max_h((height - px(32.)).max(px(1.)))
                    .object_fit(ObjectFit::Contain)
                    .with_fallback(|| image_state("图片加载失败，请检查文件或链接"))
                    .with_loading(|| image_state("正在加载图片…")),
            )
            .into_any_element()
    }
}

fn image_state(message: &'static str) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(message)
        .into_any_element()
}
impl Render for Preview {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let height=if self.fullscreen {w.viewport_size().height}
            else {(w.viewport_size().height-px(32.)).min(px(if self.resource{768.}else{672.}))};
        let navigation=self.image_navigation(cx);
        let feedback=self.operations.read(cx).feedback(cx);
        let content_height=(height-px(48.)-if navigation.is_some(){px(37.)}else{px(0.)}
            -if feedback.is_some(){px(34.)}else{px(0.)}
            -if self.error.is_some(){px(44.)}else{px(0.)}).max(px(1.));
        v_flex()
            .relative()
            .h(height)
            .w_full()
            .rounded(px(if self.fullscreen { 0. } else { 26. }))
            .bg(c.background)
            .text_color(c.foreground)
            .child(self.header(cx))
            .when_some(self.error.clone(), |v, e| {
                v.child(div().p_3().text_color(c.danger()).child(text(e)))
            })
            .children(feedback)
            .children(navigation)
            .child(div().relative().flex_1().min_h_0().overflow_hidden().child(self.body(content_height)))
            .child(Metrics::new(1., cx).close().top(px(8.)).right(px(8.)))
    }
}
