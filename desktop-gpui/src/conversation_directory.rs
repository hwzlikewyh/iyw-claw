use super::*;
use crate::{
    project_reference::{children, Choice, Nodes},
    service::{Project, Service},
};
use gpui_kit::{
    assets::IconName,
    component::{
        h_flex,
        input::{Textarea, TextareaState},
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
    Notice(String),
    Text(Entity<TextareaState>, bool),
    Rich(Entity<WebView>),
}
struct Directory {
    api: Service,
    project: Project,
    directories: HashMap<PathBuf, Nodes>,
    expanded: HashSet<PathBuf>,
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
        view.update(cx, |d, cx| d.load_directory(root, cx));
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
        } else {
            self.selected = Some(item.path.clone());
            self.preview = Preview::Notice("正在加载预览…".into());
            self.request += 1;
            let root = Path::new(&self.project.path);
            if let Ok(path) = item.path.strip_prefix(root) {
                let ext = path
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase();
                if matches!(
                    ext.as_str(),
                    "csv"
                        | "tsv"
                        | "pdf"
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
                    self.load_text(path.to_path_buf(), w, cx);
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
    fn load_text(&self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        #[derive(serde::Deserialize)]
        struct TextFile {
            content: String,
            truncated: bool,
        }
        const MAX_BYTES: usize = 2 * 1024 * 1024;
        let api = self.api.clone();
        let root = self.project.path.clone();
        let generation = self.request;
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<TextFile>(
                        "read_file_preview",
                        serde_json::json!({"rootPath":root,"path":path,"maxBytes":MAX_BYTES}),
                    )
                })
                .await;
            let _ = view.update_in(cx, |d, w, cx| {
                if d.request != generation {
                    return;
                }
                d.preview = match result {
                    Ok(file) => {
                        let field = cx.new(|cx| TextareaState::new(w, cx).soft_wrap(false));
                        field.update(cx, |s, cx| s.set_value(file.content, w, cx));
                        Preview::Text(field, file.truncated)
                    }
                    Err(e) => Preview::Notice(e),
                };
                cx.notify();
            });
        })
        .detach();
    }
}

#[path = "conversation_directory_view.rs"]
mod view;
