use super::dialog::view::action_button;
use super::*;
use crate::{motion::DialogLayout, native_dialog::NativeDialog};
use gpui_webview::WebView;
use std::{
    path::PathBuf,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
#[path = "library_browser_preview.rs"]
mod browser_preview;
#[path = "library_preview_content.rs"]
mod content;
#[path = "library_preview_fullscreen.rs"]
mod fullscreen;
#[path = "library_media_toolbar.rs"]
mod media_toolbar;
#[path = "library_native_preview.rs"]
mod native;
use crate::workspace_pages::artwork;

pub(super) fn file_url(file: &Value) -> Option<url::Url> {
    ["fileUrl", "tosUrl"]
        .iter()
        .filter_map(|k| url::Url::parse(field(file, k)).ok())
        .find(|u| matches!(u.scheme(), "https" | "http") && u.host_str().is_some())
}
enum Body {
    Loading,
    Artwork(Entity<artwork::Artwork>),
    Image(PathBuf, Entity<RetainAllImageCache>),
    Pixels(Arc<RenderImage>),
    #[cfg(target_os = "windows")]
    Pdf(Entity<crate::native_pdf::Pdf>),
    Text(crate::preview::Preview),
    Browser(Entity<WebView>),
    Error(String),
}
type CaseAction = Rc<dyn Fn(&mut Window, &mut App)>;

enum PreviewOwner {
    Library(WeakEntity<Library>),
    Case { reload: CaseAction, image_source: Option<CaseAction> },
}

struct Document {
    api: Service,
    file: Value,
    body: Body,
    copy: Option<tempfile::TempPath>,
    owner: PreviewOwner,
    task: Option<Task<()>>,
    generation: u64,
    fullscreen: bool,
    zoom: f64,
    playback_rate: f64,
    browser_loading: bool,
    browser_recovering: bool,
    browser_error: bool,
    speed_menu: Option<Entity<gpui_kit::component::menu::PopupMenu>>,
    menu_bounds: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    #[cfg(target_os = "windows")]
    clip_stamp: crate::webview_corners::ClipStamp,
    cancelled: Arc<AtomicBool>,
    modal: Option<WeakEntity<NativeDialog>>,
}
fn document((api, file, owner): (Service, Value, PreviewOwner), cx: &mut App) -> Entity<Document> {
    cx.new(|cx| {
        cx.on_release(|s: &mut Document, cx| s.release(cx)).detach();
        Document {
            api,
            file,
            body: Body::Loading,
            copy: None,
            owner,
            task: None,
            generation: 0,
            fullscreen: false,
            zoom: 1.,
            playback_rate: 1.,
            browser_loading: false,
            browser_recovering: false,
            browser_error: false,
            speed_menu: None,
            menu_bounds: Default::default(),
            #[cfg(target_os = "windows")]
            clip_stamp: Default::default(),
            cancelled: Default::default(),
            modal: None,
        }
    })
}

pub(crate) fn case_preview(
    (api, file): (Service, Value),
    (reload, image_source): (CaseAction, Option<CaseAction>),
    (w, cx): (&mut Window, &mut App),
) -> AnyView {
    let view = document((api, file, PreviewOwner::Case { reload, image_source }), cx);
    view.update(cx, |s, cx| s.load(w, cx));
    view.into()
}

pub(super) fn open(library: &Library, file: Value, w: &mut Window, cx: &mut Context<Library>) {
    let Some(workspace) = library.owner.upgrade() else {
        return;
    };
    let owner = PreviewOwner::Library(cx.weak_entity());
    let view = document((library.api.clone(), file, owner), cx);
    let body = view.clone();
    let modal = workspace.update(cx, |s, cx| {
        s.open_native_dialog(
            (
                DialogLayout::ConversationTools,
                "查看文档",
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(|_| true),
            ),
            w,
            cx,
        )
    });
    view.update(cx, |s, cx| {
        s.modal = Some(modal.downgrade());
        s.load(w, cx);
    });
}
impl Drop for Document {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}
impl Document {
    fn release(&mut self, cx: &mut App) {
        self.release_browser(cx);
        self.release_pixels(cx);
    }
    fn dismiss(&self, w: &mut Window, cx: &mut App) {
        self.cancelled.store(true, Ordering::Release);
        if let Body::Browser(web) = &self.body {
            web.update(cx, |web, _| {
                let _ = web
                    .raw()
                    .evaluate_script("window.dispatchEvent(new Event('iyw-preview-close'))");
                web.hide();
            });
        }
        if let Some(modal) = &self.modal {
            NativeDialog::dismiss(modal, w, cx);
        }
    }
    fn retry(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let library = match &self.owner {
            PreviewOwner::Case { reload, .. } => return reload(w, cx),
            PreviewOwner::Library(library) => library,
        };
        if file_url(&self.file).is_none() {
            self.dismiss(w, cx);
            let _ = library.update(cx, |s, cx| s.load_files(Duration::ZERO, cx));
            return;
        }
        self.load(w, cx);
    }
    fn load(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.release_pixels(cx);
        self.cancelled.store(true, Ordering::Release);
        self.cancelled = Default::default();
        if let Body::Browser(web) = &self.body {
            web.update(cx, |web, _| web.hide());
        }
        self.zoom = 1.;
        self.playback_rate = 1.;
        self.browser_loading = false;
        self.browser_recovering = false;
        self.browser_error = false;
        self.speed_menu = None;
        self.menu_bounds.set(None);
        #[cfg(target_os = "windows")]
        self.clip_stamp.set(None);
        self.body = Body::Loading;
        self.copy = None;
        self.task = None;
        self.generation += 1;
        let Some(url) = file_url(&self.file) else {
            self.body = Body::Error("文件暂无可访问的预览地址，请刷新目录后重试。".into());
            cx.notify();
            return;
        };
        let ext = content::extension(&self.file);
        let title=field(&self.file,"fileName");
        let binary = match ext.as_str() {
            "glb" | "gltf" => Some("model"),
            #[cfg(not(windows))]
            "pdf" => Some("pdf"),
            _ if matches!(self.owner, PreviewOwner::Case { .. }) => artwork::format(&format!("preview.{ext}")),
            _ => artwork::format(&format!("preview.{ext}"))
                .or_else(|| artwork::format(title))
                .or_else(|| artwork::format(url.path())),
        };
        if let Some(kind) = binary {
            let source = json!({"kind":kind,"title":title,"src":url.as_str(),"library":true});
            self.body=Body::Artwork(artwork::Artwork::open((&self.api,source),w,cx));
            cx.notify();
            return;
        }
        if !content::native(&ext) {
            self.browser(url, &ext, w, cx);
            return;
        }
        let source = (url, ext, title.to_owned());
        self.fetch_native(source, w, cx);
    }
    fn fetch_native(
        &mut self,
        source: (url::Url, String, String),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let api = self.api.clone();
        let renderer = cx.svg_renderer().clone();
        let text_limit = match self.owner {
            PreviewOwner::Case { .. } => native::CASE_TEXT_LIMIT,
            PreviewOwner::Library(_) => crate::preview::MAX_BYTES,
        };
        let generation = self.generation;
        let cancelled = self.cancelled.clone();
        self.task = Some(cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { native::fetch(api, source, (cancelled, renderer, text_limit)) })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                if s.generation != generation || s.cancelled.load(Ordering::Acquire) {
                    return;
                }
                s.body = result.and_then(|item| s.mount(item, w, cx)).unwrap_or_else(Body::Error);
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn browser(&mut self, url: url::Url, ext: &str, w: &Window, cx: &mut Context<Self>) {
        let generation = self.generation;
        let view = cx.weak_entity();
        self.browser_loading = true;
        let builder = self.browser_builder(url, ext, w, cx);
        self.task = Some(crate::web_mount::preview(builder, (w, cx), move |result, _, cx| {
            let _ = view.update(cx, |s, cx| {
                if s.generation != generation || s.cancelled.load(Ordering::Acquire) {
                    return;
                }
                s.body = match result {
                    Ok(web) => {
                        let web = cx.new(|_| web);
                        browser_preview::configure(
                            &web,
                            json!({"zoom":s.zoom,"rate":s.playback_rate}),
                            cx,
                        );
                        Body::Browser(web)
                    }
                    Err(e) => Body::Error(format!("文档加载失败：{e}")),
                };
                cx.notify();
            });
        }));
        cx.notify();
    }
}
#[path = "library_preview_view.rs"]
mod view;
