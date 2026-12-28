use super::*;
use crate::{dialog_controls::Metrics, motion::DialogLayout, native_dialog::NativeDialog};
use gpui_kit::base::Button;
use std::{path::PathBuf, rc::Rc};
#[path = "reply_artifact_collection.rs"]
mod collection;
use collection::Collection;
#[path="reply_artifact_image.rs"] mod photo;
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
            _ if super::operations::image_artifact(item) => return None,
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
    owns_fullscreen: bool,
    menu: Option<Entity<gpui_kit::component::menu::PopupMenu>>,
    operations: Entity<super::ArtifactOperations>,
    images: Vec<Artifact>,
    collection: Option<Collection>,
    resource: bool,
    workspace: WeakEntity<Workspace>,
    photo: photo::Photo,
    image_wheel: crate::gallery_wheel::GalleryWheel,
}
impl Workspace {
    pub(super) fn select_reply_image(&mut self, (id, group): (i64, &[i64]), w: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.reply_artifacts.items.iter().find(|a|a.id==id).cloned() else { return };
        let mut ids = group.iter().copied().peekable();
        let images = self.reply_artifacts.items.iter()
            .filter(|a|ids.next_if_eq(&a.id).is_some())
            .cloned().collect();
        self.present_artifact((item, None, images, false, false, None), w, cx);
    }

    pub(super) fn select_reply_artifact(&mut self, id: i64, w: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.reply_artifacts.items.iter().find(|item|item.id==id).cloned() else { return };
        self.open_reply_artifact(item,w,cx);
    }
    pub(super) fn open_reply_artifact(&mut self, item: Artifact, w: &mut Window, cx: &mut Context<Self>) {
        if !self.reply_artifacts.contains(&item) { return; }
        if let Some(source) = design::source(&item).filter(|_| self.dialog_count == 0 && self.page_view.is_none()) {
            return self.show_design_file(source, w, cx);
        }
        let root = self.project.as_ref().map(|p| PathBuf::from(&p.path));
        self.present_artifact((item, root, vec![], false, false, None), w, cx);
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
        self.present_artifact((item.into(), root, images, true, reader, None), w, cx);
    }
    fn present_artifact(
        &mut self,
        (item, root, images, resource, reader, collection): (Artifact, Option<PathBuf>, Vec<Artifact>, bool, bool, Option<Collection>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(api) = self.api.clone() else { return };
        let owner = cx.weak_entity();
        let operations = cx.new(|cx| super::ArtifactOperations::new(api.clone(), owner.clone(), cx));
        let root = root.as_deref();
        let body = if collection.as_ref().is_none_or(|list| list.showing) {
            FileContent::open((&item, self.api.as_ref(), root, reader), w, cx)
        } else { None };
        let view = cx.new(|cx| {
            cx.observe(&operations, |_, _, cx| cx.notify()).detach();
            header::watch(&body, resource, w, cx);
            Preview {
                api,
                item,
                modal: None,
                body,
                error: None,
                fullscreen: false,
                owns_fullscreen: false,
                menu: None,
                operations,
                images,
                collection,
                resource,
                workspace:owner,
                photo: Default::default(),
                image_wheel: Default::default(),
            }
        });
        view.update(cx, |s,cx| {
            cx.on_release(|s,cx|s.photo.clear(cx)).detach();
            s.load_photo(cx);
        });
        self.show_artifact_dialog(view, w, cx);
    }

    fn show_artifact_dialog(&mut self, view: Entity<Preview>, w: &mut Window, cx: &mut Context<Self>) {
        let layout = view.read(cx).layout();
        let title = if view.read(cx).collection.is_some() {
            super::view::artifact_label("currentReplyTitle")
        } else { "成果预览" };
        let body = view.clone();
        let guard = view.downgrade();
        let modal = self.open_native_dialog(
            (
                layout, title,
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
#[path = "reply_artifact_body.rs"]
mod body;
