use super::*;
use serde::Deserialize;
#[derive(Deserialize)]
struct Event {
    key: String,
    status: String,
}

impl Document {
    pub(super) fn browser_builder(
        &self,
        url: url::Url,
        ext: &str,
        w: &Window,
        cx: &Context<Self>,
    ) -> wry::WebViewBuilder<'static> {
        let key = uuid::Uuid::new_v4().to_string();
        let generation = self.generation;
        let view = cx.weak_entity();
        let context = w.to_async(cx);
        let builder = content::browser(url, ext, &key).with_ipc_handler(move |request| {
            let Ok(source) = url::Url::parse(&request.uri().to_string()) else {
                return;
            };
            let local = (source.scheme() == "iywpreview" && source.host_str() == Some("localhost"))
                || (source.scheme() == "http" && source.host_str() == Some("iywpreview.localhost"));
            if !local || source.path() != format!("/{key}") {
                return;
            }
            let Ok(event) = serde_json::from_str::<Event>(request.body()) else {
                return;
            };
            if event.key != key
                || !matches!(event.status.as_str(), "ready" | "error" | "recovering")
            {
                return;
            }
            let view = view.clone();
            context
                .spawn(async move |cx| {
                    let _ = view.update_in(cx, |s, _, cx| {
                        if s.generation != generation || s.cancelled.load(Ordering::Acquire) {
                            return;
                        }
                        s.browser_loading = event.status == "recovering";
                        s.browser_recovering = event.status == "recovering";
                        s.browser_error = event.status == "error";
                        if matches!(event.status.as_str(), "recovering" | "error") {
                            eprintln!("文档预览状态：{}", event.status);
                        }
                        cx.notify();
                    });
                })
                .detach();
        });
        let view = cx.weak_entity();
        let timeout = if matches!(ext, "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx") {
            65
        } else {
            45
        };
        cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(timeout))
                .await;
            let _ = view.update(cx, |s, cx| {
                if s.generation == generation && s.browser_loading {
                    s.browser_loading = false;
                    s.browser_error = true;
                    cx.notify();
                }
            });
        })
        .detach();
        builder
    }
    pub(super) fn media(&self) -> bool {
        matches!(
            content::extension(&self.file).as_str(),
            "mp4"
                | "webm"
                | "mov"
                | "m4v"
                | "ogv"
                | "mkv"
                | "mp3"
                | "wav"
                | "ogg"
                | "m4a"
                | "aac"
                | "flac"
                | "opus"
        )
    }
    pub(super) fn browser_body(&self, web: &Entity<WebView>, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut body = v_flex().size_full().min_h_0();
        if self.media() {
            body = body.child(self.media_toolbar(cx));
        }
        if self.browser_loading {
            body = body.child(
                div()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(text(if self.browser_recovering {
                        "文档尚未显示，正在重新加载…"
                    } else {
                        "正在加载文档…"
                    })),
            );
        }
        if self.browser_error {
            body = body.child(
                h_flex()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .text_color(c.danger())
                            .child(text("预览加载失败，请重试。")),
                    )
                    .child(
                        action_button("retry-browser-preview", "重试", 0, cx)
                            .on_click(cx.listener(|s, _, w, cx| s.retry(w, cx))),
                    ),
            );
        }
        let content = div().relative().flex_1().min_h_0().child(web.clone());
        #[cfg(target_os = "windows")]
        let content = content.child(crate::webview_corners::clip(
            web.clone(),
            crate::webview_corners::Corners::All(0.),
            (self.clip_stamp.clone(), Some(self.menu_bounds.clone())),
        ));
        body.child(content)
    }
    pub(super) fn release_browser(&mut self, cx: &mut App) {
        self.cancelled.store(true, Ordering::Release);
        if let Body::Browser(web) = &self.body {
            web.update(cx, |web, _| {
                let _ = web
                    .raw()
                    .evaluate_script("window.dispatchEvent(new Event('iyw-preview-close'))");
                web.hide();
            });
        }
    }
    pub(super) fn media_settings(&mut self, cx: &mut Context<Self>) {
        if let Body::Browser(web) = &self.body {
            configure(web, json!({"zoom":self.zoom,"rate":self.playback_rate}), cx);
        }
        cx.notify();
    }
}
pub(super) fn configure(web: &Entity<WebView>, data: Value, cx: &App) {
    let script=format!("window.__iywPreviewSettings={data};window.dispatchEvent(new Event('iyw-preview-settings'))");
    if let Err(error) = web.read(cx).raw().evaluate_script(&script) {
        eprintln!("更新文件预览控制失败：{error}");
    }
}
