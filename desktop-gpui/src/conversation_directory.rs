use super::*;
use crate::{
    project_reference::{children, Choice, Nodes},
    service::{Project, Service},
};
use gpui_kit::{
    assets::IconName,
    component::{
        h_flex,
        menu::{ContextMenuExt, PopupMenuItem},
        Icon,
    },
};
use gpui_webview::WebView;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

enum Preview {
    Loading,
    Notice(String),
    Text(Entity<crate::native_text_preview::TextPreview>),
    Rich(Entity<WebView>),
    #[cfg(target_os="windows")]
    Pdf(Entity<crate::native_pdf::Pdf>),
    #[cfg(target_os="windows")]
    Html(Entity<crate::html_document::HtmlDocument>),
}
struct Directory {
    api: Service,
    project: Project,
    directories: HashMap<PathBuf, Nodes>,
    expanded: HashSet<PathBuf>,
    visible_rows: Rc<Vec<view::Row>>,
    selected: Option<PathBuf>,
    preview: Preview,
    request: u64,
}
impl Workspace {
    pub(super) fn open_workspace_directory(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let (Some(api), Some(project)) = (self.api.clone(), self.project.clone()) else {
            return;
        };
        let root = PathBuf::from(&project.path);
        let view = cx.new(|_| Directory {
            api,
            project,
            directories: Default::default(),
            expanded: Default::default(),
            visible_rows: Default::default(),
            selected: None,
            preview: Preview::Notice("选择文件以预览".into()),
            request: 0,
        });
        let body = view.clone();
        self.open_native_dialog(
            (
                DialogLayout::ConversationTools,
                "当前工作区文件",
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(|_| true),
            ),
            w,
            cx,
        );
        view.update(cx, |d, cx| {
            d.load_directory(root, cx);
            d.rebuild_rows();
        });
    }
}

impl Directory {
    fn load_directory(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if matches!(
            self.directories.get(&path),
            Some(Nodes::Loading | Nodes::Ready(_))
        ) {
            return;
        }
        self.directories.insert(path.clone(), Nodes::Loading);
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let parent = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move { children(&api, &parent) })
                .await;
            let _ = view.update(cx, |d, cx| {
                d.directories.insert(path, result.into());
                d.rebuild_rows();
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn select(&mut self, item: &Choice, w: &mut Window, cx: &mut Context<Self>) {
        if item.directory {
            if !self.expanded.remove(&item.path) {
                self.expanded.insert(item.path.clone());
                self.load_directory(item.path.clone(), cx);
            }
            self.rebuild_rows();
        } else {
            if self.selected.as_ref() == Some(&item.path)
                && !matches!(self.preview, Preview::Notice(_)) {
                return;
            }
            self.selected = Some(item.path.clone());
            self.preview = Preview::Loading;
            self.request += 1;
            let root = Path::new(&self.project.path);
            if let Ok(path) = item.path.strip_prefix(root) {
                let ext = path
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase();
                #[cfg(target_os="windows")]
                if ext=="pdf"{
                    self.preview=Preview::Pdf(crate::native_pdf::Pdf::open(item.path.clone(),w,cx));
                    cx.notify();return;
                }
                #[cfg(target_os="windows")]
                if matches!(ext.as_str(), "html" | "htm" | "zip") {
                    self.preview = Preview::Html(crate::html_document::HtmlDocument::open(
                        (item.path.clone(), Some(root.to_path_buf())), w, cx));
                    cx.notify();
                    return;
                }
                if matches!(
                    ext.as_str(),
                    "pdf"
                        | "glb"
                        | "gltf"
                        | "mp4"
                        | "webm"
                        | "mov"
                        | "m4v"
                        | "ogv"
                        | "mkv"
                        | "mp3"
                        | "wav"
                        | "ogg"
                        | "m4a"
                        | "aac"
                        | "flac"
                        | "opus"
                        | "docx"
                        | "xlsx"
                        | "pptx"
                        | "png"
                        | "jpg"
                        | "jpeg"
                        | "gif"
                        | "svg"
                        | "webp"
                        | "bmp"
                        | "ico"
                ) {
                    self.load_rich(path, w, cx);
                } else {
                    self.preview = Preview::Text(crate::native_text_preview::TextPreview::open(
                        (self.api.clone(), root.to_owned(), path.to_owned()), w, cx));
                }
            }
        }
        cx.notify();
    }
    fn load_rich(&mut self, path: &Path, w: &mut Window, cx: &mut Context<Self>) {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("section", "file")
            .append_pair("folder", &self.project.id.to_string())
            .append_pair("file", &path.to_string_lossy())
            .finish();
        let builder = self
            .api
            .panel_builder(&format!("{}/workspace/panel?{query}", self.api.origin), cx);
        let generation = self.request;
        let owner = cx.weak_entity();
        match builder {
            Ok(builder) => crate::web_mount::mount(builder, w, cx, move |result, _, cx| {
                let _ = owner.update(cx, |d, cx| {
                    if d.request == generation {
                        d.preview = match result {
                            Ok(web) => Preview::Rich(cx.new(|_| web)),
                            Err(e) => Preview::Notice(e),
                        };
                        cx.notify();
                    }
                });
            }),
            Err(e) => self.preview = Preview::Notice(e),
        }
    }

}

#[path = "conversation_directory_view.rs"]
mod view;
