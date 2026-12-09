use gpui_kit::*;
use gpui_webview::WebView;

type Builder = wry::WebViewBuilder<'static>;
type ResultView = Result<WebView, String>;

pub(crate) fn memory_target(view: &WebView, active: bool) {
    #[cfg(windows)]
    {
        use wry::{MemoryUsageLevel, WebViewExtWindows};
        let level = if active { MemoryUsageLevel::Normal } else { MemoryUsageLevel::Low };
        // 旧版 WebView2 可能没有该接口；可见性和标签生命周期独立处理。
        let _ = view.raw().set_memory_usage_level(level);
    }
    #[cfg(not(windows))]
    let _ = (view, active);
}
pub fn browser(
    profile: std::path::PathBuf,
    configure: impl for<'a> FnOnce(wry::WebViewBuilder<'a>) -> wry::WebViewBuilder<'a> + 'static,
    w: &Window,
    cx: &App,
    ready: impl FnOnce(ResultView, &mut Window, &mut App) + 'static,
) {
    w.spawn(cx, async move |cx| {
        let mut profile = wry::WebContext::new(Some(profile));
        let builder = configure(wry::WebViewBuilder::new_with_web_context(&mut profile));
        let _ = cx.update(|w, cx| {
            let result = WebView::build(builder, w, cx).map_err(|e| e.to_string());
            ready(result, w, cx);
        });
    })
    .detach();
}

pub fn mount(
    builder: Builder,
    w: &Window,
    cx: &App,
    ready: impl FnOnce(ResultView, &mut Window, &mut App) + 'static,
) {
    w.spawn(cx, async move |cx| {
        let _ = cx.update(|w, cx| {
            let result = WebView::build(builder, w, cx).map_err(|err| err.to_string());
            ready(result, w, cx);
        });
    })
    .detach();
}
