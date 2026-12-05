use gpui_kit::*;
use gpui_webview::WebView;
use std::{rc::Rc, time::Duration};
use wry::{WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

type Factory = Rc<dyn Fn(WebViewBuilder<'static>) -> WebViewBuilder<'static>>;
const IDLE_RETENTION: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Environment {
    factory: Option<Factory>,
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
