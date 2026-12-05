use crate::native_text_preview::csv::{Sheet, Table};
use gpui_kit::component::text::{TextView, TextViewState};
use gpui_kit::*;
use gpui_webview::WebView;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

pub const MAX_BYTES: u64 = 512 * 1024;

pub enum Document {
    #[cfg(windows)]
    Pdf(PathBuf),
    Text {
        name: String,
        format: String,
        source: String,
        sheet: Option<(Sheet, bool)>,
    },
}

impl Document {
    pub fn read(path: PathBuf) -> Result<Self, String> {
        let format = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        #[cfg(windows)]
        if format == "pdf" {
            return std::path::absolute(path)
                .map(Self::Pdf)
                .map_err(|error| format!("无法解析 PDF 路径：{error}"));
        }
        if !matches!(
            format.as_str(),
            "md" | "markdown" | "txt" | "html" | "htm" | "csv" | "tsv"
        ) {
            let formats = if cfg!(windows) {
                "PDF、Markdown、TXT、CSV、TSV 和静态 HTML"
            } else {
                "Markdown、TXT、CSV、TSV 和静态 HTML"
            };
            return Err(format!("此入口支持{formats}文件"));
        }
        let file = File::open(&path).map_err(|error| format!("无法打开文件：{error}"))?;
        if !file
            .metadata()
            .map_err(|error| error.to_string())?
            .is_file()
        {
            return Err("请选择普通文件".into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(format!("预览上限为 {} KiB", MAX_BYTES / 1024));
        }
        let source = String::from_utf8(bytes).map_err(|_| "文件需要使用 UTF-8 编码")?;
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let sheet = match format.as_str() {
            "csv" => Some(Sheet::read(&source, ',')),
            "tsv" => Some(Sheet::read(&source, '\t')),
            _ => None,
        };
        Ok(Self::Text {
            name,
            format,
            source,
            sheet,
        })
    }

    pub fn mount(self, window: &mut Window, cx: &mut App) -> Result<Preview, String> {
        let (name, format, source, sheet) = match self {
            #[cfg(windows)]
            Self::Pdf(path) => {
                let title = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let view = crate::native_pdf::Pdf::open(path, window, cx);
                return Ok(Preview { title, body: Body::Pdf(view) });
            }
            Self::Text { name, format, source, sheet } => (name, format, source, sheet),
        };
        let body = match (sheet, format.as_str()) {
            (Some((sheet, clipped)), _) => Body::Sheet(cx.new(|cx| Table::new(sheet, cx)), clipped),
            (_, "html" | "htm") => Body::Web(html_view(&source, window, cx)),
            (_, "md" | "markdown") => {
                Body::Markdown(cx.new(|cx| TextViewState::markdown(&source, cx)))
            }
            _ => Body::Text(source.into()),
        };
        Ok(Preview {
            title: name,
            body,
        })
    }
}

enum Body {
    #[cfg(windows)]
    Pdf(Entity<crate::native_pdf::Pdf>),
    Sheet(Entity<Table>, bool),
    Markdown(Entity<TextViewState>),
    Text(SharedString),
    Web(Entity<HtmlDocument>),
}

pub struct Preview {
    pub title: String,
    body: Body,
}

impl Preview {
    pub fn element(&self) -> AnyElement {
        match &self.body {
            #[cfg(windows)]
            Body::Pdf(view) => view.clone().into_any_element(),
            Body::Sheet(table, clipped) => {
                let mut view = gpui_kit::component::v_flex()
                    .size_full()
                    .child(div().flex_1().min_h_0().child(table.clone()));
                if *clipped {
                    view = view.child(div().p_2().text_xs().child("仅显示前 5000 行、100 列"));
                }
                view.into_any_element()
            }
            Body::Web(view) => view.clone().into_any_element(),
            Body::Markdown(state) => scroll_content(TextView::new(state).selectable(true)),
            Body::Text(text) => scroll_content(text.clone()),
        }
    }

    pub fn visible(&self, show: bool, cx: &mut App) {
        if let Body::Web(view) = &self.body {
            view.update(cx, |html, cx| {
                html.visible = show;
                if let Some(web) = &html.web {
                    web.update(cx, |web, _| if show { web.show() } else { web.hide() });
                }
            });
        }
    }
}

fn scroll_content(content: impl IntoElement) -> AnyElement {
    div()
        .id("file-content")
        .size_full()
        .overflow_y_scroll()
        .p_3()
        .child(content)
        .into_any_element()
}

struct HtmlDocument {
    web: Option<Entity<WebView>>,
    visible: bool,
    error: Option<String>,
}
impl Render for HtmlDocument {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        match &self.web {
            Some(web) => div().size_full().child(web.clone()),
            None => div()
                .p_3()
                .child(self.error.as_deref().unwrap_or("正在加载预览…").to_owned()),
        }
    }
}
fn html_view(source: &str, window: &mut Window, cx: &mut App) -> Entity<HtmlDocument> {
    const URL: &str = "iywpreview://localhost/document";
    const WINDOWS_URL: &str = "http://iywpreview.localhost/document";
    const POLICY: &str = "sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:; form-action 'none'; base-uri 'none'";
    let bytes = source.as_bytes().to_owned();
    let builder = wry::WebViewBuilder::new()
        .with_incognito(true)
        .with_devtools(false)
        .with_javascript_disabled()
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
        .with_url(URL);
    let document = cx.new(|_| HtmlDocument {
        web: None,
        visible: true,
        error: None,
    });
    let target = document.downgrade();
    crate::web_mount::mount(builder, window, cx, move |result, _, cx| {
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
    document
}
