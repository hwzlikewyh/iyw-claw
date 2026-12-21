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
use content::LocalCopy;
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
    #[cfg(target_os = "windows")]
    Pdf(Entity<crate::native_pdf::Pdf>),
    Text(crate::preview::Preview),
    Browser(Entity<WebView>),
    Error(String),
}
struct Document {
    api: Service,
    file: Value,
    body: Body,
    copy: Option<LocalCopy>,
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
pub(super) fn open(library: &Library, file: Value, w: &mut Window, cx: &mut Context<Library>) {
    let Some(workspace) = library.owner.upgrade() else {
        return;
    };
    let view = cx.new(|cx| {
        cx.on_release(|s: &mut Document, cx| s.release_browser(cx))
            .detach();
        Document {
            api: library.api.clone(),
            file,
            body: Body::Loading,
            copy: None,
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
    });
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
    fn load(&mut self, w: &mut Window, cx: &mut Context<Self>) {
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
        if let Some(kind)=artwork::format(&format!("preview.{ext}"))
            .or_else(||artwork::format(title)).or_else(||artwork::format(url.path())) {
            let source=json!({"kind":kind,"title":title,"src":url.as_str()});
            self.body=Body::Artwork(artwork::Artwork::open((&self.api,source),w,cx));
            cx.notify();
            return;
        }
        if matches!(ext.as_str(), "glb" | "gltf") {
            self.body =
                Body::Error("当前原生预览尚不支持此 3D 模型，请从文件菜单下载后打开。".into());
            cx.notify();
            return;
        }
        if !content::native(&ext) {
            self.browser(url, &ext, w, cx);
            return;
        }
        let generation = self.generation;
        let cancelled = self.cancelled.clone();
        self.task = Some(cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { content::fetch(url, (&ext, &cancelled)) })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                if s.generation != generation || s.cancelled.load(Ordering::Acquire) {
                    return;
                }
                match result {
                    Ok(copy) => {
                        s.body = content::mount(&copy, w, cx).unwrap_or_else(Body::Error);
                        s.copy = Some(copy);
                    }
                    Err(e) => s.body = Body::Error(e),
                }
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
        crate::web_mount::mount(builder, w, cx, move |result, _, cx| {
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
        });
        cx.notify();
    }
}
#[path = "library_preview_view.rs"]
mod view;
