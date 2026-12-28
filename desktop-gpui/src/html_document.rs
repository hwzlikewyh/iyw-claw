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
use crate::webview_corners as corners;
use source::Source;
#[path = "html_document_environment.rs"]
mod environment;
#[path = "html_loading.rs"]
mod loading;
#[path = "html_view_mode.rs"]
mod mode;
#[path = "html_reader.rs"]
mod reader;
use gpui_kit::component::text::TextViewState;

pub(crate) struct HtmlDocument {
    path: PathBuf,
    root: Option<PathBuf>,
    source: Option<Arc<Source>>,
    web: Option<Entity<WebView>>,
    recycle: Option<environment::Key>,
    error: Option<String>,
    cancel: Arc<AtomicBool>,
    generation: u64,
    bottom_radius: f32,
    clip_stamp: corners::ClipStamp,
    ready: bool,
    visible: bool,
    window_visible: bool,
    switching: Option<Task<()>>,
    reader_unavailable: bool,
    notice: Option<&'static str>,
    resume: Option<reader::Position>,
    awaiting_layout: bool,
    building: Option<Task<()>>,
    reveal: Option<Task<()>>,
    reading: Option<reader::Reading>,
    entry: Option<String>,
    pub(crate) title: Option<String>,
    prefer_reading: bool,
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
        Self::open_mode((path, root, false), w, cx)
    }

    pub(crate) fn open_mode(
        (path, root, prefer_reading): (PathBuf, Option<PathBuf>, bool),
        w: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            Self::watch_lifetime(w, cx);
            let mut view = Self {
                path,
                root,
                source: None,
                web: None,
                recycle: None,
                error: None,
                cancel: Arc::new(AtomicBool::new(false)),
                generation: 0,
                bottom_radius: 0.,
                clip_stamp: Default::default(),
                ready: false,
                visible: true,
                window_visible: w.is_visible(),
                switching: None,
                reader_unavailable: false,
                notice: None,
                resume: None,
                awaiting_layout: false,
                building: None,
                reveal: None,
                reading: None,
                entry: None,
                title: None,
                prefer_reading,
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

    fn drop_web(&mut self, cx: &mut App) {
        self.building.take();
        self.reveal.take();
        self.ready_task.take();
        self.web = None;
        if self.recycle.take().is_some() {
            environment::release(cx);
        }
        self.ready = false;
        self.awaiting_layout = false;
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.error = None;
        self.switching.take();
        self.reader_unavailable = false;
        self.notice = None;
        self.resume = None;
        self.drop_web(cx);
        self.release_reader(cx);
        self.entry = None;
        self.title = None;
        self.source = None;
        self.generation += 1;
    }

    fn load(&mut self, w: &Window, cx: &mut Context<Self>) {
        self.reset(cx);
        let generation = self.generation;
        let (path, root, cancel) = (self.path.clone(), self.root.clone(), self.cancel.clone());
        let prefer = self.prefer_reading;
        let recent = Source::recent(cx);
        cx.spawn_in(w, async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let source = Source::load((&path, root.as_deref()), cancel.clone(), recent)?;
                    if cancel.load(Ordering::Relaxed) {
                        return Err("预览已关闭".to_owned());
                    }
                    let content = reader::read(&source, prefer)?;
                    let title = if content.is_none() { reader::early_title(&source) } else { None };
                    Ok::<_, String>((source, content, title))
                })
                .await;
            let _ = owner.update_in(cx, |s, w, cx| {
                if s.generation != generation {
                    return;
                }
                match result {
                    Ok((source, content, title)) => {
                        s.title = title;
                        s.loaded((source, content), w, cx);
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn loaded(
        &mut self,
        (source, content): (Arc<Source>, Option<reader::Content>),
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        self.source = Some(source.clone());
        let [entry] = source.entries.as_slice() else { return };
        if let Some(mut html) = content {
            environment::discard_idle(cx);
            self.entry = Some(entry.clone());
            self.title = html.title.take();
            self.reading = Some(html.mount(w, cx));
        } else {
            self.mount(entry, w, cx);
        }
    }

    fn mount(&mut self, entry: &str, w: &Window, cx: &mut Context<Self>) {
        let Some(source) = self.source.clone() else { return };
        self.generation += 1;
        self.entry = Some(entry.to_owned());
        self.error = None;
        cx.notify();
        let generation = self.generation;
        let ready = self.track_ready(cx);
        if self.recycle.is_none() {
            environment::acquire(cx);
        }
        let key = environment::Key::new(&source, entry, w);
        if let Some((web, reused)) = environment::take(&key, ready.clone(), cx) {
            self.recycle = Some(reused);
            self.attach(web, cx);
            return;
        }
        let builder = protocol::configured(entry, &key, cx).with_visible(false);
        key.bind(ready);
        self.recycle = Some(key);
        let owner = cx.weak_entity();
        self.building = Some(crate::web_mount::preview(builder, (w, cx), move |result, _, cx| {
            let _ = owner.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                match result {
                    Ok(web) => {
                        environment::remember(&web, cx);
                        let view = cx.new(|_| web);
                        s.attach(view, cx);
                    }
                    Err(error) => s.failed(error, cx),
                }
            });
        }));
    }

    fn attach(&mut self, web: Entity<WebView>, cx: &mut Context<Self>) {
        self.clip_stamp.set(None);
        self.web = Some(web);
        self.awaiting_layout = true;
        cx.notify();
    }

    fn failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error);
        self.drop_web(cx);
        cx.notify();
    }

    fn show_document(&mut self, cx: &mut Context<Self>) {
        self.reveal = None;
        if self.shown() {
            if let Some(view) = &self.web {
                view.update(cx, |web, _| web.show());
            }
        }
        cx.notify();
    }

    fn track_ready(&mut self, cx: &mut Context<Self>) -> environment::Ready {
        self.ready = false;
        let generation = self.generation;
        let (send, receive) = async_channel::bounded::<Option<String>>(1);
        self.ready_task = Some(cx.spawn(async move |owner, cx| {
            if let Ok(title) = receive.recv().await {
                let _ = owner.update(cx, |s, cx| {
                    if s.generation == generation {
                        if title.is_some() {
                            s.title = title;
                        }
                        s.ready = true;
                        s.restore_web_position(cx);
                    }
                });
            }
        }));
        send
    }
}

#[path = "html_protocol.rs"]
mod protocol;

#[path = "html_document_view.rs"]
mod view;
