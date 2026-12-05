use crate::{appearance::Colors, attachment::Attachment};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    assets::IconName,
    component::{h_flex, input::InlineTokenContext, tooltip::Tooltip, Icon},
    *,
};

pub(crate) fn render(
    file: &Attachment,
    token: &InlineTokenContext,
    owner: &WeakEntity<crate::workspace::Workspace>,
    w: &Window,
    cx: &App,
) -> AnyElement {
    let c = Colors::get(cx);
    let label = file.name.clone();
    let width = token.available_width().min(w.rem_size() * 18.);
    if file.image || (!file.directory && matches!(file_icon(&label), IconName::FileImage)) {
        let path = owner.upgrade().and_then(|ws| ws.read(cx).attachments.get(&file.id)
            .and_then(|p| p["local_path"].as_str()).map(std::path::PathBuf::from))
            .unwrap_or_else(|| std::path::PathBuf::from(&file.source));
        let file = file.clone();
        let owner = owner.clone();
        return gpui_kit::base::Button::new(SharedString::from(format!("attachment-preview-{}", file.id)))
            .accessibility_label(format!("预览图片 {label}")).cursor_pointer()
            .child(h_flex().max_w(width.min(w.rem_size() * 11.)).gap_1()
                .child(image_cache(retain_all(SharedString::from(format!("draft-image-{}",file.id))))
                    .size(rems(3.2)).overflow_hidden().rounded(rems(0.5)).border_1().border_color(c.border)
                    .child(img(path.clone()).size_full().object_fit(ObjectFit::Cover)))
                .child(div().min_w_0().truncate().text_xs().child(label)))
            .on_click(move |_, w, cx| {
                cx.stop_propagation();
                crate::message_image::preview_attachment(&owner, &file, &path, w, cx);
            }).into_any_element();
    }
    h_flex()
        .id("attachment-reference")
        .role(Role::Image)
        .aria_label(format!("file: {label}"))
        .max_w(width)
        .min_w_0()
        .gap_1()
        .px(px(6.))
        .py(px(2.))
        .rounded(px(4.))
        .border_1()
        .border_color(c.border.opacity(0.7))
        .bg(c.muted.opacity(0.45))
        .text_color(c.foreground.opacity(0.8))
        .text_size(rems(0.875 * 0.82))
        .line_height(relative(1.))
        .font_weight(FontWeight::MEDIUM)
        .when(token.is_selected(), |s| {
            s.bg(c.primary.opacity(0.15)).border_color(c.primary)
        })
        .child(
            Icon::from(if file.directory {
                IconName::Folder
            } else {
                file_icon(&label)
            })
            .size(px(14.))
            .flex_shrink_0(),
        )
        .child(div().min_w_0().truncate().child(label.clone()))
        .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
        .into_any_element()
}
pub(crate) fn file_icon(name: &str) -> IconName {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "csv" | "ods" | "xls" | "xlsx" => IconName::FileSpreadsheet,
        "7z" | "bz2" | "gz" | "rar" | "tar" | "xz" | "zip" => IconName::Archive,
        "gif" | "jpeg" | "jpg" | "png" | "webp" => IconName::FileImage,
        "css" | "go" | "html" | "java" | "js" | "json" | "jsx" | "py" | "rs" | "sh" | "sql"
        | "ts" | "tsx" | "vue" | "xml" | "yaml" | "yml" => IconName::FileCode,
        "doc" | "docx" | "md" | "pdf" | "rtf" | "txt" => IconName::FileText,
        _ => IconName::File,
    }
}
