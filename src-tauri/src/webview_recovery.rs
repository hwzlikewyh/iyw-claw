use std::time::{Duration, Instant};

use tauri::{plugin, webview::PlatformWebview, Runtime};
use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    },
    ProcessFailedEventHandler,
};

const RELOAD_INTERVAL: Duration = Duration::from_secs(30);

pub(crate) fn plugin<R: Runtime>() -> plugin::TauriPlugin<R> {
    plugin::Builder::new("webview-recovery")
        .on_webview_ready(|webview| {
            let label = webview.label().to_owned();
            let handler_label = label.clone();
            let result = webview.with_webview(move |platform| {
                if let Err(error) = watch(&platform, handler_label.clone()) {
                    tracing::warn!(window = %handler_label, %error, "WebView2 恢复监听注册失败");
                }
            });
            if let Err(error) = result {
                tracing::warn!(window = %label, %error, "无法访问 WebView2 控制器");
            }
        })
        .build()
}

fn watch(platform: &PlatformWebview, label: String) -> windows_core::Result<()> {
    let mut last_reload: Option<Instant> = None;
    let handler = ProcessFailedEventHandler::create(Box::new(move |sender, args| {
        let (Some(sender), Some(args)) = (sender, args) else {
            return Ok(());
        };
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        // 回调在 WebView2 所在线程执行，sender 和 args 只在本次调用内使用。
        unsafe { args.ProcessFailedKind(&mut kind)? };
        if kind != COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
            return Ok(());
        }
        let now = Instant::now();
        if last_reload.is_some_and(|last| now.duration_since(last) < RELOAD_INTERVAL) {
            tracing::warn!(window = %label, "WebView2 渲染进程短时间内再次退出，已暂停自动重载");
            return Ok(());
        }
        last_reload = Some(now);
        tracing::warn!(window = %label, "WebView2 渲染进程退出，正在重载页面");
        if let Err(error) = unsafe { sender.Reload() } {
            tracing::error!(window = %label, %error, "WebView2 页面重载失败");
        }
        Ok(())
    }));
    let mut token = 0;
    // with_webview 在主线程执行，注册后由 WebView2 持有回调。
    unsafe {
        platform
            .controller()
            .CoreWebView2()?
            .add_ProcessFailed(&handler, &mut token)
    }
}
