use crate::native_text_preview::csv::{Sheet, Table};
use gpui_kit::component::text::{TextView, TextViewState};
use gpui_kit::*;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
#[path = "preview_static_web.rs"]
mod static_web;
use static_web::{html_view, HtmlDocument};

pub const MAX_BYTES: u64 = 512 * 1024;

pub enum Document {
    #[cfg(windows)]
    NativeHtml(String, crate::html_document::StaticContent),
    #[cfg(windows)]
    Gif(PathBuf),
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
        if format == "gif" { return Ok(Self::Gif(path)); }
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
                "PDF、GIF、Markdown、TXT、CSV、TSV 和静态 HTML"
            } else {
                "Markdown、TXT、CSV、TSV 和静态 HTML"
            };
            return Err(format!("此入口支持{formats}文件"));
        }
        let source = read_source(&path, read_limit(&format))?;
        Self::from_text(path, format, source)
    }

    fn from_text(path: PathBuf, format: String, source: String) -> Result<Self, String> {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        #[cfg(windows)]
        if matches!(format.as_str(), "html" | "htm") {
            if let Some(mut content) = crate::html_document::StaticContent::static_html(&source) {
                return Ok(Self::NativeHtml(content.title.take().unwrap_or(name), content));
            }
            if source.len() as u64 > MAX_BYTES {
                return Err("此文件不适合原生阅读，请从工作台按原版预览。".into());
            }
        }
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
            Self::NativeHtml(title, content) => {
                return Ok(Preview { title, body: Body::Native(content.mount_static(cx)) });
            }
            #[cfg(windows)]
            Self::Gif(path) => {
                let title = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let player = crate::gif_player::Player::file(path, window, cx);
                return Ok(Preview { title, body: Body::Gif(player) });
            }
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
            (_, "html" | "htm") => Body::Web(html_view(source, window, cx)),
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

fn read_source(path: &std::path::Path, limit: u64) -> Result<String, String> {
    let file = File::open(path).map_err(|error| format!("无法打开文件：{error}"))?;
    let info = file.metadata().map_err(|error| error.to_string())?;
    if !info.is_file() {
        return Err("请选择普通文件".into());
    }
    if info.len() > limit {
        return Err(format!("预览上限为 {} KiB", limit / 1024));
    }
    let mut bytes = Vec::with_capacity(info.len() as usize);
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > limit {
        return Err(format!("预览上限为 {} KiB", limit / 1024));
    }
    String::from_utf8(bytes).map_err(|_| "文件需要使用 UTF-8 编码".into())
}

fn read_limit(_format: &str) -> u64 {
    #[cfg(windows)]
    if matches!(_format, "html" | "htm") {
        return crate::html_document::StaticContent::STATIC_LIMIT;
    }
    MAX_BYTES
}

enum Body {
    Native(AnyView),
    Design(Entity<crate::reply_artifacts::DesignPanel>),
    #[cfg(windows)]
    Gif(Entity<crate::gif_player::Player>),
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
    pub(crate) fn heading(&self, cx: &App) -> Div {
        let c = crate::appearance::Colors::get(cx);
        let title = self.title.clone();
        let hint = title.clone();
        div().flex_1().min_w_0().child(
            div().id("preview-document-title")
                .w_full().truncate().text_sm()
                .text_color(c.foreground)
                .font_weight(FontWeight::MEDIUM)
                .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
                .child(crate::dialog_controls::text(title)),
        )
    }

    pub(crate) fn project_text(
        (api, root, relative): (crate::service::Service, PathBuf, PathBuf),
        w: &Window,
        cx: &mut App,
    ) -> Self {
        let title = relative.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let content = crate::native_text_preview::TextPreview::open((api, root, relative), w, cx);
        Self { title, body: Body::Native(content.into()) }
    }

    #[cfg(windows)]
    pub(crate) fn workspace_gif((root, path): (PathBuf, PathBuf), w: &mut Window, cx: &mut App) -> Self {
        let title = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let player = crate::gif_player::Player::workspace((root,path), w, cx);
        Self { title, body: Body::Gif(player) }
    }
    pub(crate) fn design(panel: Entity<crate::reply_artifacts::DesignPanel>) -> Self {
        Self { title: "设计预览".into(), body: Body::Design(panel) }
    }
    pub(crate) fn panel(&self) -> Option<&Entity<crate::reply_artifacts::DesignPanel>> {
        match &self.body { Body::Design(panel) => Some(panel), _ => None }
    }
    pub fn element(&self) -> AnyElement {
        match &self.body {
            Body::Design(panel) => panel.clone().into_any_element(),
            #[cfg(windows)]
            Body::Gif(view) => view.clone().into_any_element(),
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
            Body::Native(view) => view.clone().into_any_element(),
            Body::Web(view) => view.clone().into_any_element(),
            Body::Markdown(state) => scroll_content(TextView::new(state).selectable(true)),
            Body::Text(text) => scroll_content(text.clone()),
        }
    }

    pub fn visible(&self, show: bool, cx: &mut App) {
        if let Body::Design(panel) = &self.body {
            panel.update(cx, |s, cx| s.show(show, cx));
        }
        #[cfg(windows)]
        if let Body::Gif(view) = &self.body {
            view.update(cx, |s, cx| s.set_shown(show, cx));
        }
        if let Body::Web(view) = &self.body {
            view.update(cx, |html, cx| html.show(show, cx));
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
