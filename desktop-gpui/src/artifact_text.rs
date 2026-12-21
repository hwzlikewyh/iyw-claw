use super::*;
use crate::appearance::Colors;
use gpui_kit::base::Button;
use gpui_kit::component::{
    h_flex,
    input::{Textarea, TextareaState},
    Icon,
};
use serde::Deserialize;
use serde_json::json;
use std::path::Path;

const LIMIT: usize = 2 * 1024 * 1024;

#[derive(Deserialize)]
pub(super) struct FileContent {
    content: String,
    truncated: bool,
}

pub(super) struct TextPreview {
    input: Entity<TextareaState>,
    truncated: bool,
}

impl FileContent {
    fn read(item: &crate::search::Artifact, api: &Service) -> Result<Self, String> {
        if item.status != "available" {
            return Err("该成果已不可用。".into());
        }
        let path = Path::new(&item.path);
        let parent = path
            .parent()
            .filter(|p| p.is_absolute())
            .ok_or("成果路径无效")?;
        let name = path.file_name().ok_or("成果路径无效")?;
        api.call(
            "read_file_preview",
            json!({
                "rootPath": parent,
                "path": name.to_string_lossy(),
                "maxBytes": LIMIT,
            }),
        )
    }
}

impl ArtifactPreview {
    pub(super) fn load_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        let api = self.api.clone();
        let item = self.item.clone();
        self.text_task = Some(cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { FileContent::read(&item, &api) })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                if s.modal.upgrade().is_none_or(|m| m.read(cx).is_closing()) {
                    return;
                }
                match result {
                    Ok(data) => {
                        let editor = cx.new(|cx| TextareaState::new(w, cx).soft_wrap(false));
                        editor.update(cx, |e, cx| e.set_value(data.content, w, cx));
                        s.text = Some(TextPreview {
                            input: editor,
                            truncated: data.truncated,
                        });
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn text_body(&self, cx: &mut Context<Self>) -> Div {
        let colors = Colors::get(cx);
        let mut header = h_flex()
            .h(px(48.))
            .flex_shrink_0()
            .px(px(12.))
            .pr(px(48.))
            .gap(px(8.))
            .border_b_1()
            .border_color(colors.border)
            .child(Icon::from(gpui_kit::assets::IconName::File).size(px(16.)))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(crate::dialog_controls::text(self.item.display_name.clone())),
            );
        for (action, label, icon) in [
            (
                0,
                "使用默认应用打开",
                gpui_kit::assets::IconName::ExternalLink,
            ),
            (1, "在文件管理器中显示", gpui_kit::assets::IconName::Folder),
            (2, "复制路径", gpui_kit::assets::IconName::Copy),
        ] {
            header = header.child(
                Button::new(label)
                    .accessibility_label(label)
                    .disabled(self.text.is_none())
                    .size(px(32.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.))
                    .hover(move |b| b.bg(colors.muted))
                    .child(Icon::from(icon).size(px(16.)))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        let path = Path::new(&s.item.path);
                        match action {
                            0 => cx.open_with_system(path),
                            1 => cx.reveal_path(path),
                            _ => cx
                                .write_to_clipboard(ClipboardItem::new_string(s.item.path.clone())),
                        }
                    })),
            );
        }
        let mut body = v_flex().size_full().child(header);
        if let Some(preview) = &self.text {
            body = body.child(
                div().flex_1().min_h_0().p(px(16.)).child(
                    Textarea::new(&preview.input)
                        .aria_label("文本预览")
                        .readonly(true)
                        .appearance(false)
                        .bordered(false)
                        .h(relative(1.))
                        .font_family("Consolas")
                        .text_size(px(12.))
                        .line_height(px(20.)),
                ),
            );
            if preview.truncated {
                body = body.child(
                    div()
                        .px(px(16.))
                        .py(px(8.))
                        .text_xs()
                        .text_color(colors.muted_fg)
                        .child(crate::dialog_controls::text("文件较大，仅显示前 2 MB")),
                );
            }
        } else {
            body = body.child(self.status(cx));
        }
        body.child(Metrics::new(1., cx).close().top(px(8.)).right(px(8.)))
    }
}
