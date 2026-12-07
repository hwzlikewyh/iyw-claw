use super::*;
use crate::{dialog_controls::Metrics, motion::DialogLayout, native_dialog::NativeDialog};
use gpui_kit::base::Button;
use std::{path::PathBuf, rc::Rc};
#[path = "reply_artifact_header.rs"]
mod header;
#[path = "reply_artifact_menu.rs"]
mod menu;

enum FileContent {
    Text(Entity<crate::native_text_preview::TextPreview>),
    #[cfg(target_os = "windows")]
    Pdf(Entity<crate::native_pdf::Pdf>),
    #[cfg(target_os = "windows")]
    Html(Entity<crate::html_document::HtmlDocument>),
}

impl FileContent {
    fn open(
        (item, api, project): (&Artifact, Option<&crate::service::Service>, Option<&std::path::Path>),
        w: &mut Window,
        cx: &mut App,
    ) -> Option<Self> {
        if item.status != "available" || item.kind != "file" { return None; }
        let path = PathBuf::from(&item.path);
        let extension = path.extension().and_then(|ext| ext.to_str())
            .unwrap_or_default().to_ascii_lowercase();
        let body = match extension.as_str() {
            #[cfg(target_os="windows")]
            "pdf" => Self::Pdf(crate::native_pdf::Pdf::open(path, w, cx)),
            #[cfg(target_os="windows")]
            "html" | "htm" | "zip" => Self::Html(crate::html_document::HtmlDocument::open(
                (path, project.map(std::path::Path::to_owned)), w, cx)),
            #[cfg(not(target_os="windows"))]
            "pdf" | "html" | "htm" | "zip" => return None,
            "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "glb" | "gltf"
            | "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "svg"
            | "mp4" | "webm" | "mov" | "m4v" | "ogv" | "mkv" | "mp3" | "wav" | "ogg"
            | "m4a" | "aac" | "flac" | "opus" | "7z" | "rar" => return None,
            _ => {
                let root = project.filter(|root| path.starts_with(root)).or(path.parent())?;
                let relative = path.strip_prefix(root).ok()?;
                Self::Text(crate::native_text_preview::TextPreview::open(
                    (api?.clone(), root.to_owned(), relative.to_owned()), w, cx))
            }
        };
        body.set_radius(26., cx);
        Some(body)
    }

    fn element(&self) -> AnyElement {
        match self {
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
            Self::Text(_) => {}
        }
    }
    fn set_occlusion(&self, bounds: Option<Bounds<Pixels>>, cx: &mut App) {
        match self {
            #[cfg(target_os="windows")]
            Self::Html(view) => view.update(cx, |s, cx| s.set_occlusion(bounds, cx)),
            _ => {},
        }
    }

}

struct Preview {
    item: Artifact,
    modal: Option<WeakEntity<NativeDialog>>,
    body: Option<FileContent>,
    saving: bool,
    error: Option<String>,
    notice: Option<String>,
    fullscreen: bool,
    menu: Option<Entity<gpui_kit::component::menu::PopupMenu>>,
}
impl Workspace {
    pub(super) fn open_reply_artifact(
        &mut self,
        item: Artifact,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.active(item.conversation_id) {
            return;
        }
        let root=self.project.as_ref().map(|p|PathBuf::from(&p.path));
        self.present_artifact(item,root,w,cx);
    }
    pub(crate) fn open_resource_artifact(&mut self,item:crate::search::Artifact,folder:i32,w:&mut Window,cx:&mut Context<Self>){
        let root=self.projects.iter().find(|p|p.id==folder).map(|p|PathBuf::from(&p.path));
        self.present_artifact(Artifact{id:item.id,conversation_id:item.conversation_id,message_id:None,
            path:item.path,display_name:item.display_name,kind:item.kind,status:item.status},root,w,cx);
    }
    fn present_artifact(&mut self,item:Artifact,root:Option<PathBuf>,w:&mut Window,cx:&mut Context<Self>){
        let root=root.as_deref();
        let body = FileContent::open((&item, self.api.as_ref(), root), w, cx);
        let view = cx.new(|_| {
            Preview {
                item,
                modal: None,
                body,
                saving: false,
                error: None,
                notice: None,
                fullscreen: false,
                menu: None,
            }
        });
        let body = view.clone();
        let guard = view.downgrade();
        let modal = self.open_native_dialog(
            (
                DialogLayout::Artifact,
                "成果预览",
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(move |cx| guard.upgrade().is_none_or(|v| !v.read(cx).saving)),
            ),
            w,
            cx,
        );
        view.update(cx, |v, _| v.modal = Some(modal.downgrade()));
    }
}
impl Preview {
    fn open(&mut self, cx: &mut Context<Self>) {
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
    fn save(&mut self, w: &Window, cx: &mut Context<Self>) {
        if self.saving || self.item.kind == "directory" {
            return;
        }
        let source = PathBuf::from(&self.item.path);
        let name = download_name(&source, &self.item.display_name);
        let directory = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join("Downloads");
        let picker = cx.prompt_for_new_path(&directory, Some(&name));
        self.saving = true;
        self.error = None;
        cx.spawn_in(w, async move |view, cx| {
            let result = match picker.await {
                Ok(Ok(Some(destination))) => {
                    cx.background_executor()
                        .spawn(async move {
                            if source
                                .canonicalize()
                                .ok()
                                .zip(destination.canonicalize().ok())
                                .is_some_and(|(a, b)| a == b)
                            {
                                return Err("保存位置与原文件相同，请选择其他位置".into());
                            }
                            std::fs::copy(source, destination)
                                .map(|_| true)
                                .map_err(|e| e.to_string())
                        })
                        .await
                }
                Ok(Ok(None)) => Ok(false),
                _ => Err("无法打开保存对话框".into()),
            };
            let _ = view.update(cx, |s, cx| {
                s.saving = false;
                match result {
                    Ok(true) => s.notice = Some("已保存".into()),
                    Ok(false) => {}
                    Err(e) => s.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn body(&self) -> AnyElement {
        if let Some(body) = &self.body {
            return body.element();
        }
        let extension = std::path::Path::new(&self.item.path)
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if self.item.status == "available" && matches!(
            extension.as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico"
        ) {
            return image_cache(retain_all("reply-artifact-image"))
                .size_full()
                .p_4()
                .child(
                    img(PathBuf::from(&self.item.path))
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                )
                .into_any_element();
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
impl Render for Preview {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        v_flex()
            .relative()
            .h(if self.fullscreen {
                w.viewport_size().height
            } else {
                (w.viewport_size().height - px(32.)).min(px(672.))
            })
            .w_full()
            .rounded(px(if self.fullscreen { 0. } else { 26. }))
            .bg(c.background)
            .text_color(c.foreground)
            .child(self.header(cx))
            .when_some(self.error.clone(), |v, e| {
                v.child(div().p_3().text_color(c.danger()).child(text(e)))
            })
            .when_some(self.notice.clone(), |v, n| {
                v.child(div().px_3().text_xs().child(text(n)))
            })
            .child(div().flex_1().min_h_0().child(self.body()))
            .child(Metrics(1.).close().top(px(8.)).right(px(8.)))
    }
}

fn download_name(source: &std::path::Path, fallback: &str) -> String {
    source
        .file_name()
        .map(|v| v.to_string_lossy().into_owned())
        .unwrap_or_else(|| fallback.to_owned())
}
