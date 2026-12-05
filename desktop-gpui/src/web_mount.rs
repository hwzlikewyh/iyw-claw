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
    #[cfg(windows)]
    let parent = ParentWindow(w.to_async(cx));
    w.spawn(cx, async move |cx| {
        let mut profile = wry::WebContext::new(Some(profile));
        let builder = configure(wry::WebViewBuilder::new_with_web_context(&mut profile));
        #[cfg(windows)]
        {
            let raw = builder.build_as_child_async(&parent).await;
            let _ = cx.update(|w, cx| {
                ready(
                    raw.map(|raw| WebView::new(raw, w, cx))
                        .map_err(|e| e.to_string()),
                    w,
                    cx,
                )
            });
        }
        #[cfg(not(windows))]
        let _ = cx.update(|w, cx| {
            let result = WebView::build(builder, w, cx).map_err(|e| e.to_string());
            ready(result, w, cx);
        });
    })
    .detach();
}

// Windows 的同步 WebView2 构造会泵送嵌套消息，可能在 GPUI 借用期间运行下一项任务。
pub fn mount(
    builder: Builder,
    w: &Window,
    cx: &App,
    ready: impl FnOnce(ResultView, &mut Window, &mut App) + 'static,
) {
    #[cfg(windows)]
    {
        let parent = ParentWindow(w.to_async(cx));
        w.spawn(cx, async move |cx| {
            let result = builder.build_as_child_async(&parent).await;
            let _ = cx.update(|w, cx| {
                let view = result
                    .map(|raw| WebView::new(raw, w, cx))
                    .map_err(|err| err.to_string());
                ready(view, w, cx);
            });
        })
        .detach();
    }
    #[cfg(not(windows))]
    {
        w.spawn(cx, async move |cx| {
            let _ = cx.update(|w, cx| {
                let result = WebView::build(builder, w, cx).map_err(|err| err.to_string());
                ready(result, w, cx);
            });
        })
        .detach();
    }
}

#[cfg(windows)]
struct ParentWindow(AsyncWindowContext);

#[cfg(windows)]
impl raw_window_handle::HasWindowHandle for ParentWindow {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        use raw_window_handle::{HandleError, WindowHandle};
        let raw = self
            .0
            .clone()
            .update(|w, _| {
                raw_window_handle::HasWindowHandle::window_handle(w).map(|handle| handle.as_raw())
            })
            .map_err(|_| HandleError::Unavailable)??;
        // Wry 在同一 UI 线程上同步取得 HWND 并建立子窗口，再等待 WebView2。
        // 每次请求都通过 GPUI 检查父窗口是否仍在。
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}
