use crate::{appearance::Colors, service::Service};
use gpui_kit::{
    component::{
        input::{Textarea, TextareaState},
        text::{TextView, TextViewState},
        v_flex,
    },
    *,
};
use serde::Deserialize;
use serde_json::json;
use std::path::{Path, PathBuf};

#[path = "native_csv_preview.rs"]
pub(crate) mod csv;

const MAX_BYTES: usize = 2 * 1024 * 1024;

#[derive(Deserialize)]
struct FileText {
    content: String,
    truncated: bool,
}

enum Content {
    Text(String),
    Markdown(String),
    Sheet(csv::Sheet),
}

enum Body {
    Loading,
    Error(String),
    Text(Entity<TextareaState>),
    Markdown(Entity<TextViewState>),
    Sheet(Entity<csv::Table>),
}

pub(crate) struct TextPreview {
    api: Service,
    root: PathBuf,
    relative: PathBuf,
    body: Body,
    truncated: bool,
}

impl TextPreview {
    pub(crate) fn open(
        (api, root, relative): (Service, PathBuf, PathBuf),
        w: &Window,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let mut preview = Self {
                api,
                root,
                relative,
                body: Body::Loading,
                truncated: false,
            };
            preview.load(w, cx);
            preview
        })
    }

    fn load(&mut self, w: &Window, cx: &mut Context<Self>) {
        let (api, root, relative) = (self.api.clone(), self.root.clone(), self.relative.clone());
        self.body = Body::Loading;
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { read(&api, &root, &relative) })
                .await;
            let _ = view.update_in(cx, |preview, w, cx| {
                preview.body = match result {
                    Ok((content, truncated)) => {
                        preview.truncated = truncated;
                        mount(content, w, cx)
                    }
                    Err(error) => Body::Error(error),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn content(&self, cx: &Context<Self>) -> AnyElement {
        match &self.body {
            Body::Loading => loading("正在加载预览", cx).into_any_element(),
            Body::Error(error) => v_flex()
                .p_4()
                .gap_2()
                .text_sm()
                .child(error.clone())
                .child(
                    crate::dialog_controls::Metrics::new(1., cx)
                        .button("retry-file-preview", "重新加载", false)
                        .accessibility_label("重新加载预览")
                        .on_click(cx.listener(|s, _, w, cx| s.load(w, cx))),
                )
                .into_any_element(),
            Body::Text(field) => div()
                .size_full()
                .p_4()
                .child(
                    Textarea::new(field)
                        .readonly(true)
                        .appearance(false)
                        .bordered(false)
                        .aria_label("文本预览")
                        .h_full()
                        .text_xs()
                        .line_height(px(20.))
                        .font_family("Consolas"),
                )
                .into_any_element(),
            Body::Markdown(state) => div()
                .id("markdown-preview")
                .size_full()
                .overflow_y_scroll()
                .p_4()
                .child(TextView::new(state).selectable(true))
                .into_any_element(),
            Body::Sheet(table) => table.clone().into_any_element(),
        }
    }
}

fn read(api: &Service, root: &Path, relative: &Path) -> Result<(Content, bool), String> {
    let file: FileText = api.call(
        "read_file_preview",
        json!({
            "rootPath": root, "path": relative, "maxBytes": MAX_BYTES
        }),
    )?;
    let extension = relative
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match extension.as_str() {
        "csv" | "tsv" => {
            let delimiter = if extension == "csv" { ',' } else { '\t' };
            let (sheet, clipped) = csv::Sheet::read(&file.content, delimiter);
            Ok((Content::Sheet(sheet), file.truncated || clipped))
        }
        "md" | "markdown" => Ok((Content::Markdown(file.content), file.truncated)),
        _ => Ok((Content::Text(file.content), file.truncated)),
    }
}

fn mount(content: Content, w: &mut Window, cx: &mut App) -> Body {
    match content {
        Content::Text(text) => {
            let field = cx.new(|cx| TextareaState::new(w, cx).soft_wrap(false));
            field.update(cx, |s, cx| s.set_value(text, w, cx));
            Body::Text(field)
        }
        Content::Markdown(text) => Body::Markdown(cx.new(|cx| TextViewState::markdown(&text, cx))),
        Content::Sheet(sheet) => Body::Sheet(cx.new(|cx| csv::Table::new(sheet, cx))),
    }
}

impl Render for TextPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::get(cx);
        let mut view = v_flex()
            .size_full()
            .min_h_0()
            .text_color(colors.foreground)
            .child(div().flex_1().min_h_0().child(self.content(cx)));
        if self.truncated {
            let notice = if matches!(self.body, Body::Sheet(_)) {
                "仅显示前 5000 行、100 列或文件限制范围内的内容"
            } else {
                "文件较大，仅显示前 2 MB"
            };
            view = view.child(
                div()
                    .px_4()
                    .py_2()
                    .text_xs()
                    .border_t_1()
                    .border_color(colors.border)
                    .text_color(colors.muted_fg)
                    .child(notice),
            );
        }
        view
    }
}

pub(crate) fn loading(message: &'static str, cx: &App) -> Div {
    let colors = Colors::get(cx);
    let spinner = crate::running_badge::spinner(
        px(16.), colors.primary, crate::running_badge::SESSION_PERIOD,
    );
    v_flex().size_full().items_center().justify_center().child(
        gpui_kit::component::h_flex()
            .gap_2()
            .px_4()
            .py_2()
            .id("preview-loading")
            .role(Role::Status)
            .aria_label(message)
            .text_sm()
            .text_color(colors.muted_fg)
            .child(spinner)
            .child(format!("{message}…")),
    )
}
