use gpui_kit::*;
use gpui_webview::WebView;

pub(super) struct HtmlDocument {
    web: Option<Entity<WebView>>,
    _building: Option<Task<()>>,
    visible: bool,
    error: Option<String>,
}
impl Render for HtmlDocument {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match &self.web {
            Some(web) => div().size_full().child(web.clone()),
            None => {
                if let Some(message) = self.error.as_ref() {
                    return div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .p_3()
                        .text_sm()
                        .child(message.clone());
                }
                crate::native_text_preview::loading("正在加载 HTML 文档", cx)
            }
        }
    }
}
fn static_builder(source: String) -> wry::WebViewBuilder<'static> {
    const URL: &str = "iywpreview://localhost/document";
    const WINDOWS_URL: &str = "http://iywpreview.localhost/document";
    const POLICY: &str = "sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:; form-action 'none'; base-uri 'none'";
    let bytes = source.into_bytes();
    wry::WebViewBuilder::new()
        .with_incognito(true)
        .with_devtools(false)
        .with_javascript_disabled()
        .with_focused(false)
        .with_custom_protocol("iywpreview".into(), move |_, request| {
            let valid = request.method() == wry::http::Method::GET
                && request.uri().path_and_query().map(|part| part.as_str()) == Some("/document");
            wry::http::Response::builder()
                .status(if valid { 200 } else { 404 })
                .header("Content-Type", "text/html; charset=utf-8")
                .header("Content-Security-Policy", POLICY)
                .header("Cache-Control", "no-store")
                .header("Referrer-Policy", "no-referrer")
                .body(if valid { bytes.clone() } else { Vec::new() }.into())
                .expect("constant preview response headers")
        })
        .with_navigation_handler(|url| matches!(url.as_str(), URL | WINDOWS_URL | "about:blank"))
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .with_url(URL)
}

pub(super) fn html_view(source: String, window: &mut Window, cx: &mut App) -> Entity<HtmlDocument> {
    let builder = static_builder(source);
    let document = cx.new(|_| HtmlDocument {
        web: None,
        _building: None,
        visible: true,
        error: None,
    });
    let target = document.downgrade();
    let task = crate::web_mount::preview(builder, (window, cx), move |result, _, cx| {
        let _ = target.update(cx, |doc, cx| {
            match result {
                Ok(mut web) => {
                    if !doc.visible {
                        web.hide();
                    }
                    doc.web = Some(cx.new(|_| web));
                }
                Err(error) => doc.error = Some(format!("网页预览创建失败：{error}")),
            }
            cx.notify();
        });
    });
    document.update(cx, |doc, _| doc._building = Some(task));
    document
}

impl HtmlDocument {
    pub(super) fn show(&mut self, visible: bool, cx: &mut App) {
        self.visible = visible;
        if let Some(web) = &self.web {
            web.update(cx, |web, _| if visible { web.show() } else { web.hide() });
        }
    }
}
