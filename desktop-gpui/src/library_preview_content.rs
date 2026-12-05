use super::*;
use std::{
    fs,
    io::{Read, Write},
};
const COPY_CHUNK: usize = 64 * 1024;

pub(super) struct LocalCopy(pub(super) PathBuf);
impl Drop for LocalCopy {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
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
pub(super) fn fetch(
    url: url::Url,
    (ext, cancelled): (&str, &AtomicBool),
) -> Result<LocalCopy, String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("预览已关闭".into());
    }
    let mut reply = ureq::get(url.as_str())
        .config()
        .timeout_global(Some(Duration::from_secs(120)))
        .timeout_per_read(Some(Duration::from_secs(15)))
        .build()
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(code) => format!("下载预览失败，HTTP {code}"),
            _ => "下载预览文件失败，请重试".into(),
        })?;
    let copy = LocalCopy(std::env::temp_dir().join(format!(
        "iyw-library-{}.{}",
        uuid::Uuid::new_v4(),
        ext
    )));
    let mut out = fs::File::create_new(&copy.0).map_err(|e| e.to_string())?;
    let mut input = reply.body_mut().as_reader();
    let mut buffer = vec![0; COPY_CHUNK];
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("预览已关闭".into());
        }
        let count = input
            .read(&mut buffer)
            .map_err(|_| "读取预览内容失败，请重试")?;
        if count == 0 {
            break;
        }
        out.write_all(&buffer[..count]).map_err(|e| e.to_string())?;
    }
    if cancelled.load(Ordering::Acquire) {
        return Err("预览已关闭".into());
    }
    Ok(copy)
}
pub(super) fn mount(copy: &LocalCopy, w: &mut Window, cx: &mut App) -> Result<Body, String> {
    let ext = copy.0.extension().and_then(|e| e.to_str()).unwrap_or("");
    match ext {
        #[cfg(target_os = "windows")]
        "pdf" => Ok(Body::Pdf(crate::native_pdf::Pdf::open(
            copy.0.clone(),
            w,
            cx,
        ))),
        "txt" | "md" | "markdown" | "csv" | "tsv" => Ok(Body::Text(
            crate::preview::Document::read(copy.0.clone())?.mount(w, cx)?,
        )),
        _ => Ok(Body::Image(copy.0.clone(), RetainAllImageCache::new(cx))),
    }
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
