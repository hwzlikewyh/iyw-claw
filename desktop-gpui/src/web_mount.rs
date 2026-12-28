use gpui_kit::*;
use gpui_webview::WebView;

type Builder = wry::WebViewBuilder<'static>;
type ResultView = Result<WebView, String>;

pub(crate) fn memory_target(view: &WebView, active: bool) {
    #[cfg(windows)]
    {
        use wry::{MemoryUsageLevel, WebViewExtWindows};
        let level = if active {
            MemoryUsageLevel::Normal
        } else {
            MemoryUsageLevel::Low
        };
        // 旧版 WebView2 可能没有该接口；可见性和标签生命周期独立处理。
        let _ = view.raw().set_memory_usage_level(level);
    }
    #[cfg(not(windows))]
    let _ = (view, active);
}
#[cfg(windows)]
pub(crate) fn set_viewport(view: &WebView, bounds: Bounds<Pixels>) -> wry::Result<()> {
    use wry::dpi::{LogicalPosition, LogicalSize};
    let origin = bounds.origin;
    let size = bounds.size;
    view.set_bounds(wry::Rect {
        position: LogicalPosition::new(f64::from(origin.x), f64::from(origin.y)).into(),
        size: LogicalSize::new(f64::from(size.width), f64::from(size.height)).into(),
    })
}

pub fn browser(
    (profile, configure): (
        std::path::PathBuf,
        impl for<'a> FnOnce(wry::WebViewBuilder<'a>) -> wry::WebViewBuilder<'a> + 'static,
    ),
    (w, cx): (&Window, &App),
    ready: impl FnOnce(ResultView, &mut Window, &mut App) + 'static,
) -> Task<()> {
    w.spawn(cx, async move |cx| {
        let mut profile = wry::WebContext::new(Some(profile));
        let builder = configure(wry::WebViewBuilder::new_with_web_context(&mut profile));
        build_child(builder, cx, ready).await;
    })
}

pub fn preview(
    builder: Builder,
    (w, cx): (&Window, &App),
    ready: impl FnOnce(ResultView, &mut Window, &mut App) + 'static,
) -> Task<()> {
    w.spawn(cx, async move |cx| build_child(builder, cx, ready).await)
}

// 浏览器沿用自己的持久目录，静态预览使用独立上下文。等待控制器时让出窗口事件循环。
async fn build_child(
    builder: wry::WebViewBuilder<'_>,
    cx: &mut AsyncWindowContext,
    ready: impl FnOnce(ResultView, &mut Window, &mut App),
) {
    #[cfg(windows)]
    {
        let Ok(pending) = cx.update(|w, _| builder.build_as_child_async(w)) else {
            return;
        };
        let result = match pending {
            Ok(build) => build.await,
            Err(error) => Err(error),
        };
        let _ = cx.update(|w, cx| {
            let page = result
                .map(|raw| WebView::new(raw, w, cx))
                .map_err(|e| e.to_string());
            ready(page, w, cx);
        });
    }
    #[cfg(not(windows))]
    let _ = cx.update(|w, cx| {
        let result = WebView::build(builder, w, cx).map_err(|e| e.to_string());
        ready(result, w, cx);
    });
}

pub fn mount(
    builder: Builder,
    w: &Window,
    cx: &App,
    ready: impl FnOnce(ResultView, &mut Window, &mut App) + 'static,
) {
    preview(builder, (w, cx), ready).detach();
}
