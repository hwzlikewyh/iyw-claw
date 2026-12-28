use super::*;
pub(super) fn extension(file: &Value) -> String {
    let configured = field(file, "fileExt").trim_start_matches('.');
    if !configured.is_empty() && configured.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return configured.to_ascii_lowercase();
    }
    std::path::Path::new(field(file, "fileName"))
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}
pub(super) fn native(ext: &str) -> bool {
    matches!(
        ext,
        "pdf"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "bmp"
            | "ico"
            | "svg"
            | "avif"
            | "apng"
            | "txt"
            | "md"
            | "markdown"
            | "csv"
            | "tsv"
    )
}
pub(super) fn browser(mut url: url::Url, ext: &str, key: &str) -> wry::WebViewBuilder<'static> {
    let office = matches!(ext, "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx");
    if office {
        let source = url.to_string();
        url = url::Url::parse("https://view.officeapps.live.com/op/embed.aspx")
            .expect("known Office preview origin");
        url.query_pairs_mut().append_pair("src", &source);
    }
    let source = escape(url.as_str());
    let office_attribute = if office { " data-office" } else { "" };
    let element=match ext{
        "mp4"|"webm"|"mov"|"m4v"|"ogv"|"mkv"=>format!("<video controls playsinline preload=\"metadata\" src=\"{source}\"></video>"),
        "mp3"|"wav"|"ogg"|"m4a"|"aac"|"flac"|"opus"=>format!("<audio controls preload=\"metadata\" src=\"{source}\"></audio>"),
        _=>format!("<iframe{office_attribute} referrerpolicy=\"no-referrer\" sandbox=\"allow-scripts allow-forms allow-popups{}\" src=\"{source}\"></iframe>",if office{" allow-same-origin"}else{""}),
    };
    let key_json = serde_json::to_string(key).expect("generated preview key");
    let script = format!(
        "{};\n{}",
        include_str!("library_preview_host.js"),
        include_str!("library_office_loading.js")
    )
    .replace("__PREVIEW_KEY__", &key_json);
    let observer = include_str!("library_office_observer.js").replace("__PREVIEW_KEY__", &key_json);
    let html=format!("<!doctype html><meta name=\"referrer\" content=\"no-referrer\"><style>html,body{{margin:0;width:100%;height:100%;background:white}}body{{display:flex;align-items:center;justify-content:center}}#viewport{{display:flex;width:100%;height:100%;overflow:auto}}#content{{display:flex;flex-shrink:0;align-items:center;justify-content:center;margin:auto;width:100%;height:100%}}iframe,video{{width:100%;height:100%;border:0}}video{{object-fit:contain;background:black}}audio{{width:90%;max-width:576px}}</style><div id=\"viewport\"><div id=\"content\">{element}</div></div><script>{script}</script>");
    let path = format!("/{key}");
    let entry = format!("iywpreview://localhost{path}");
    let mapped = format!("http://iywpreview.localhost{path}");
    wry::WebViewBuilder::new()
        .with_incognito(true)
        .with_devtools(false)
        .with_visible(false)
        .with_initialization_script_for_main_only(observer, false)
        .with_custom_protocol("iywpreview".into(), move |_, request| {
            let valid = request.method() == wry::http::Method::GET && request.uri().path() == path;
            wry::http::Response::builder()
                .status(if valid { 200 } else { 404 })
                .header("Content-Type", "text/html; charset=utf-8")
                .header("Referrer-Policy", "no-referrer")
                .header("Cache-Control", "no-store")
                .body(std::borrow::Cow::Owned(if valid {
                    html.as_bytes().to_vec()
                } else {
                    Vec::new()
                }))
                .expect("constant document response")
        })
        .with_url(entry.clone())
        .with_navigation_handler(move |url| url == entry || url == mapped)
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
}
fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
