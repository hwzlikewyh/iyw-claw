use crate::{appearance::Colors, dialog_controls::text};
use gpui_kit::{base::Button, component::v_flex, *};
use gpui_webview::WebView;
use std::{
    path::PathBuf,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
#[path = "html_document_source.rs"]
mod source;
use source::Source;
use crate::webview_corners as corners;
#[path = "html_document_environment.rs"]
mod environment;

pub(crate) struct HtmlDocument {
    path: PathBuf,
    root: Option<PathBuf>,
    source: Option<Arc<Source>>,
    web: Option<Entity<WebView>>,
    error: Option<String>,
    cancel: Arc<AtomicBool>,
    generation: u64,
    bottom_radius: f32,
    clip_stamp: corners::ClipStamp,
    ready: bool,
    ready_task: Option<Task<()>>,
    occlusion: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
}

impl Drop for HtmlDocument {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl HtmlDocument {
    pub(crate) fn open(
        (path, root): (PathBuf, Option<PathBuf>),
        w: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            environment::acquire(cx);
            cx.on_release(|_: &mut Self, cx| environment::release(cx))
                .detach();
            let mut view = Self {
                path,
                root,
                source: None,
                web: None,
                error: None,
                cancel: Arc::new(AtomicBool::new(false)),
                generation: 0,
                bottom_radius: 0.,
                clip_stamp: Default::default(),
                ready: false,
                ready_task: None,
                occlusion: Default::default(),
            };
            view.load(w, cx);
            view
        })
    }

    pub(crate) fn set_radius(&mut self, radius: f32, cx: &mut Context<Self>) {
        self.bottom_radius = radius;
        cx.notify();
    }

    pub(crate) fn set_occlusion(&mut self, bounds: Option<Bounds<Pixels>>, cx: &mut Context<Self>) {
        if self.occlusion.get() != bounds {
            self.occlusion.set(bounds);
            self.clip_stamp.set(None);
            cx.notify();
        }
    }

    fn load(&mut self, w: &Window, cx: &mut Context<Self>) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.error = None;
        self.generation += 1;
        let generation = self.generation;
        let (path, root, cancel) = (self.path.clone(), self.root.clone(), self.cancel.clone());
        cx.spawn_in(w, async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { Source::load((&path, root.as_deref()), cancel) })
                .await;
            let _ = owner.update_in(cx, |s, w, cx| {
                if s.generation != generation {
                    return;
                }
                match result {
                    Ok(source) => {
                        let entry = source
                            .entries
                            .first()
                            .filter(|_| source.entries.len() == 1)
                            .cloned();
                        s.source = Some(source);
                        if let Some(entry) = entry {
                            s.mount(&entry, w, cx);
                        }
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn mount(&mut self, entry: &str, w: &Window, cx: &mut Context<Self>) {
        let Some(source) = self.source.clone() else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        let owner = cx.weak_entity();
        let ready = self.track_ready(cx);
        let builder = environment::prepare(builder(source, entry, cx.background_executor().clone()), cx).with_on_page_load_handler(
            move |event, url| {
                if matches!(event, wry::PageLoadEvent::Finished)
                    && (url.starts_with("iywhtml://localhost/")
                        || url.starts_with("http://iywhtml.localhost/"))
                {
                    let _ = ready.try_send(());
                }
            },
        );
        crate::web_mount::mount(builder, w, cx, move |result, _, cx| {
            let _ = owner.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                match result {
                    Ok(web) => {
                        environment::remember(&web, cx);
                        s.clip_stamp.set(None);
                        s.web = Some(cx.new(|_| web));
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        });
    }

    fn track_ready(&mut self, cx: &mut Context<Self>) -> async_channel::Sender<()> {
        self.ready = false;
        let generation = self.generation;
        let (send, receive) = async_channel::bounded(1);
        self.ready_task = Some(cx.spawn(async move |owner, cx| {
            if receive.recv().await.is_ok() {
                let _ = owner.update(cx, |s, cx| {
                    if s.generation == generation {
                        s.ready = true;
                        cx.notify();
                    }
                });
            }
        }));
        send
    }
}

fn builder(source: Arc<Source>, entry: &str, executor: BackgroundExecutor) -> wry::WebViewBuilder<'static> {
    let url = Source::url(entry);
    let allowed = url.replace("iywhtml://localhost", "http://iywhtml.localhost");
    let navigation = url.clone();
    wry::WebViewBuilder::new()
        .with_incognito(true)
        .with_devtools(false)
        .with_asynchronous_custom_protocol("iywhtml".into(), move |_, request, respond| {
            let source = source.clone();
            executor.spawn(async move {
                let result = (request.method() == wry::http::Method::GET)
                    .then(|| source.resource(&request.uri().to_string()))
                    .transpose();
                respond.respond(response(result.ok().flatten()));
            }).detach();
        })
        .with_navigation_handler(move |url| {
            let base = url.split('#').next().unwrap_or("");
            base == navigation || base == allowed || base == "about:blank"
        })
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .with_url(url)
}

fn response(resource: Option<(Vec<u8>, &'static str)>) -> wry::http::Response<Vec<u8>> {
    // 与原 HtmlPreview 一样允许页面脚本，但不赋予文件页面宿主权限或同源身份。
    const POLICY: &str = "sandbox allow-scripts allow-popups allow-forms allow-modals; default-src 'none'; img-src data: blob: https: http: iywhtml:; media-src data: blob: https: http: iywhtml:; style-src 'unsafe-inline' data: https: http: iywhtml:; font-src data: https: http: iywhtml:; script-src 'unsafe-inline' 'unsafe-eval' data: blob: https: http: iywhtml:; connect-src https: http: iywhtml:; form-action https: http:; base-uri 'none'; frame-src 'none'";
    let status = if resource.is_some() { 200 } else { 404 };
    let (bytes, mime) = resource.unwrap_or_else(|| (Vec::new(), "text/plain"));
    wry::http::Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Content-Security-Policy", POLICY)
        .header("Access-Control-Allow-Origin", "null")
        .header("Cache-Control", "no-store")
        .header("Referrer-Policy", "no-referrer")
        .body(bytes)
        .expect("constant HTML preview headers")
}

impl HtmlDocument {
    fn document_view(&self, web: &Entity<WebView>) -> Div {
        div().size_full().child(
            div()
                .id("html-preview-content")
                .role(Role::Document)
                .aria_label(if self.ready {
                    "HTML 文档"
                } else {
                    "正在加载 HTML 文档"
                })
                .relative()
                .size_full()
                .child(web.clone())
                .child(corners::clip(
                    web.clone(),
                    corners::Corners::Bottom(self.bottom_radius),
                    (self.clip_stamp.clone(), Some(self.occlusion.clone())),
                )),
        )
    }
}

impl Render for HtmlDocument {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(web) = &self.web {
            return self.document_view(web);
        }
        let mut body = v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .p_6()
            .text_sm()
            .text_color(Colors::get(cx).muted_fg);
        if let Some(error) = &self.error {
            return body.child(text(error.clone())).child(
                Button::new("reload-html")
                    .accessibility_label("重新加载 HTML")
                    .child(text("重新加载"))
                    .on_click(cx.listener(|s, _, w, cx| s.load(w, cx))),
            );
        }
        if let Some(source) = self.source.as_ref().filter(|s| s.entries.len() > 1) {
            body = body.child(text("选择要预览的 HTML 文件"));
            for (index, entry) in source.entries.iter().enumerate() {
                let entry = entry.clone();
                body = body.child(
                    Button::new(("html-entry", index))
                        .accessibility_label(entry.clone())
                        .child(text(entry.clone()))
                        .on_click(cx.listener(move |s, _, w, cx| s.mount(&entry, w, cx))),
                );
            }
            return body;
        }
        body.child(text("正在加载 HTML…"))
    }
}
