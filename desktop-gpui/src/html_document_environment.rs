use super::Source;
use gpui_kit::*;
use gpui_webview::WebView;
use std::{cell::RefCell, path::PathBuf};
use std::{rc::Rc, time::Duration};
use wry::{WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

type Factory = Rc<dyn Fn(WebViewBuilder<'static>) -> WebViewBuilder<'static>>;
const IDLE_RETENTION: Duration = Duration::from_secs(6);
const BLANK: &str = "about:blank";
type Ready = async_channel::Sender<()>;

#[derive(Clone)]
pub(super) struct Key {
    host: WindowId,
    root: Option<PathBuf>,
    pub(super) url: String,
    pub(super) ready: Rc<RefCell<Option<Ready>>>,
}

impl Key {
    pub(super) fn new(source: &Source, entry: &str, w: &Window) -> Self {
        Self {
            host: w.window_handle().window_id(),
            root: source.root.clone(),
            url: Source::url(entry).replace("iywhtml://localhost", "http://iywhtml.localhost"),
            ready: Default::default(),
        }
    }

    fn matches(&self, next: &Self) -> bool {
        self.root.is_some() && self.host == next.host && self.root == next.root && self.url == next.url
    }

    pub(super) fn bind(&self, ready: Ready) {
        *self.ready.borrow_mut() = Some(ready);
    }
}

struct Blank {
    key: Key,
    web: Entity<WebView>,
    _expiry: Task<()>,
}

#[derive(Default)]
struct Environment {
    factory: Option<Factory>,
    idle: Option<Blank>,
    active: usize,
    generation: u64,
}
impl Global for Environment {}

pub(super) fn acquire(cx: &mut App) {
    if cx.try_global::<Environment>().is_none() {
        cx.set_global(Environment::default());
    }
    let state = cx.global_mut::<Environment>();
    state.active += 1;
    state.generation += 1;
}

pub(super) fn prepare(builder: WebViewBuilder<'static>, cx: &App) -> WebViewBuilder<'static> {
    match cx
        .try_global::<Environment>()
        .and_then(|state| state.factory.as_ref())
    {
        Some(factory) => factory(builder),
        None => builder,
    }
}

pub(super) fn remember(web: &WebView, cx: &mut App) {
    let state = cx.global_mut::<Environment>();
    if state.factory.is_none() {
        let environment = web.raw().environment();
        state.factory = Some(Rc::new(move |builder| {
            builder.with_environment(environment.clone())
        }));
    }
}

pub(super) fn release(cx: &mut App) {
    let state = cx.global_mut::<Environment>();
    state.active = state.active.saturating_sub(1);
    if state.active != 0 {
        return;
    }
    let generation = state.generation;
    cx.spawn(async move |cx| {
        cx.background_executor().timer(IDLE_RETENTION).await;
        let _ = cx.update(|cx| {
            let state = cx.global_mut::<Environment>();
            if state.active == 0 && state.generation == generation {
                state.factory = None;
            }
        });
    })
    .detach();
}

pub(super) fn take(key: &Key, ready: Ready, cx: &mut App) -> Option<(Entity<WebView>, Key)> {
    let idle = cx.global_mut::<Environment>().idle.take()?;
    if !idle.key.matches(key) {
        return None;
    }
    idle.key.bind(ready);
    let loaded = idle.web.update(cx, |web, _| {
        if web.raw().url().ok().as_deref() != Some(BLANK) {
            return false;
        }
        if web.raw().load_url(&idle.key.url).is_err() {
            return false;
        }
        crate::web_mount::memory_target(web, true);
        true
    });
    loaded.then_some((idle.web, idle.key))
}

pub(super) fn park(key: Key, web: Entity<WebView>, cx: &mut App) {
    if key.root.is_none() {
        return;
    }
    let blank = web.update(cx, |w, _| {
        w.hide();
        crate::web_mount::memory_target(w, false);
        w.raw().load_url(BLANK).is_ok()
    });
    if blank {
        keep(key, web, cx);
    }
}

fn keep(key: Key, web: Entity<WebView>, cx: &mut App) {
    let id = web.entity_id();
    let expiry = cx.spawn(async move |cx| {
        cx.background_executor().timer(IDLE_RETENTION).await;
        let _ = cx.update(|cx| {
            let state = cx.global_mut::<Environment>();
            if state.idle.as_ref().is_some_and(|slot| slot.web.entity_id() == id) {
                state.idle = None;
                if state.active == 0 {
                    state.factory = None;
                }
            }
        });
    });
    cx.global_mut::<Environment>().idle = Some(Blank {
        key,
        web,
        _expiry: expiry,
    });
}
