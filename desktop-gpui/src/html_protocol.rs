use super::*;

// 同一窗口、相同规范化根目录和入口才可复用。压缩包以独立快照打开，不能沿用旧内容。
pub(super) fn configured(
    source: Arc<Source>,
    (entry, key): (&str, &environment::Key),
    cx: &App,
) -> wry::WebViewBuilder<'static> {
    let document = Source::url(entry);
    let key = key.clone();
    let builder = builder(source, entry, cx.background_executor().clone());
    environment::prepare(builder, cx).with_on_page_load_handler(move |event, url| {
        if !matches!(event, wry::PageLoadEvent::Finished) {
            return;
        }
        if url == document || url == key.url {
            if let Some(ready) = key.ready.borrow_mut().take() {
                let _ = ready.try_send(());
            }
        }
    })
}

fn builder(
    source: Arc<Source>,
    entry: &str,
    executor: BackgroundExecutor,
) -> wry::WebViewBuilder<'static> {
    let url = Source::url(entry);
    let allowed = url.replace("iywhtml://localhost", "http://iywhtml.localhost");
    let navigation = url.clone();
    wry::WebViewBuilder::new()
        .with_incognito(true)
        .with_devtools(false)
        .with_focused(false)
        .with_asynchronous_custom_protocol("iywhtml".into(), move |_, request, respond| {
            let source = source.clone();
            executor
                .spawn(async move {
                    let result = (request.method() == wry::http::Method::GET)
                        .then(|| source.resource(&request.uri().to_string()))
                        .transpose();
                    respond.respond(response(result.ok().flatten()));
                })
                .detach();
        })
        .with_navigation_handler(move |url| {
            let base = url.split('#').next().unwrap_or("");
            base == navigation || base == allowed || base == "about:blank"
        })
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
}

fn response(resource: Option<(Vec<u8>, &'static str)>) -> wry::http::Response<Vec<u8>> {
    // 与原 HtmlPreview 一样允许页面脚本，但不赋予文件页面宿主权限或同源身份。
    const POLICY: &str = "sandbox allow-scripts allow-popups allow-forms allow-modals; default-src 'none'; img-src data: blob: https: http: iywhtml:; media-src data: blob: https: http: iywhtml:; style-src 'unsafe-inline' data: https: http: iywhtml:; font-src data: https: http: iywhtml:; script-src 'unsafe-inline' 'unsafe-eval' data: blob: https: http: iywhtml:; connect-src https: http: iywhtml:; form-action https: http:; base-uri 'none'; frame-src 'none'";
    let status = if resource.is_some() { 200 } else { 404 };
    let (bytes, mime) = resource.unwrap_or_else(|| (Vec::new(), "text/plain"));
    wry::http::Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Content-Security-Policy", POLICY)
        .header("Access-Control-Allow-Origin", "null")
        .header("Cache-Control", "no-store")
        .header("Referrer-Policy", "no-referrer")
        .body(bytes)
        .expect("constant HTML preview headers")
}
