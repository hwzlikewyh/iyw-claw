use gpui_kit::*;
use gpui_webview::WebView;

type Builder = wry::WebViewBuilder<'static>;
type ResultView = Result<WebView, String>;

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
