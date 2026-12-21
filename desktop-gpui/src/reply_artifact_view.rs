use super::*;
use gpui_kit::{assets::IconName, base::Button};
impl Workspace {
    pub(crate) fn open_registered_file(
        &mut self,
        path: &std::path::Path,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(item) = self
            .reply_artifacts
            .items
            .iter()
            .find(|item| {
                self.active(item.conversation_id) && std::path::Path::new(&item.path) == path
            })
            .cloned()
        else {
            return false;
        };
        self.open_reply_artifact(item, w, cx);
        true
    }
    pub(crate) fn reply_artifact_cards(
        &self,
        registration: &Registration,
        cx: &Context<Self>,
    ) -> Div {
        let items: Vec<_> = self
            .reply_artifacts
            .items
            .iter()
            .filter(|a| {
                self.active(a.conversation_id)
                    && registration.matches(
                        a,
                        self.project.as_ref().map(|p| std::path::Path::new(&p.path)),
                    )
            })
            .collect();
        if items.is_empty() {
            return div();
        }
        let c = Colors::get(cx);
        let mut cards = h_flex().items_stretch().gap_2();
        for item in &items {
            cards = cards.child(self.reply_artifact_tile(item, cx));
        }
        let more = (items.len() > 4).then(|| {
            let all = items.iter().map(|item| (*item).clone()).collect::<Vec<_>>();
            Button::new(("reply-artifact-all", items[0].id as usize))
                .accessibility_label("查看全部本轮成果")
                .h_7().rounded_full()
                .hover(move |v| v.bg(c.muted))
                .focus_visible(move |v| v.bg(c.muted).text_color(c.primary_text()))
                .text_xs()
                .px_2()
                .child("查看全部")
                .on_click(cx.listener(move |s, _, w, cx| {
                    s.open_reply_artifact_collection(all.clone(), w, cx)
                }))
        });
        v_flex()
            .w_full()
            .min_w_0()
            .mt_3()
            .pt_3()
            .border_t_1()
            .border_color(c.border.opacity(0.6))
            .child(artifact_header(items.len(), c, more))
            .child(
                div()
                    .id(("reply-artifacts", items[0].id as usize))
                    .w_full()
                    .overflow_x_scroll()
                    .child(cards),
            )
    }
    fn reply_artifact_tile(&self, item: &Artifact, cx: &Context<Self>) -> Button {
        let c = Colors::get(cx);
        let selected = item.clone();
        let (kind, icon) = artifact_type(item);
        let status = match item.status.as_str() {
            "missing" => "文件已不存在",
            "inaccessible" => "无法访问",
            _ => "可用",
        };
        Button::new(("reply-artifact", item.id as usize))
            .accessibility_label(format!("预览成果：{}", item.display_name))
             .tooltip({
                let name = item.display_name.clone();
                move |w, cx| gpui_kit::component::tooltip::Tooltip::new(name.clone()).build(w, cx)
            })
            .flex()
            .items_center()
            .justify_start()
            .w(px(192.))
            .min_h(px(64.))
            .flex_shrink_0()
            .gap_2()
            .px_3()
            .py_2()
            .rounded(px(8.))
            .border_1()
            .border_color(c.border)
            .bg(c.panel.opacity(0.4))
            .hover(move |v| v.bg(c.muted))
            .child(
                h_flex()
                    .size(px(36.))
                    .flex_shrink_0()
                    .justify_center()
                    .rounded(px(10.))
                    .bg(artifact_color(kind))
                    .border_1()
                    .border_color(white().opacity(0.2))
                    .child(Icon::from(icon).size(px(20.)).text_color(white())),
            )
            .child(artifact_description(item, (kind, status), c))
            .on_click(
                cx.listener(move |s, _, w, cx| s.open_reply_artifact(selected.clone(), w, cx)),
            )
    }
}
pub(super) fn artifact_type(item: &Artifact) -> (&'static str, IconName) {
    if item.kind == "directory" {
        return ("文件夹", IconName::Folder);
    }
    let extension = std::path::Path::new(&item.path)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match extension.as_str() {
        "pdf" | "doc" | "docx" | "txt" | "md" | "markdown" => ("文档", IconName::FileText),
        "zip" | "7z" | "rar" => ("压缩包", IconName::FileArchive),
        "png" | "jpg" | "jpeg" | "webp" | "svg" | "gif" => ("图片", IconName::FileImage),
        "xls" | "xlsx" | "csv" | "tsv" => ("表格", IconName::FileSpreadsheet),
        "html" | "htm" | "js" | "ts" | "py" | "rs" => ("代码", IconName::FileCode),
        _ => ("文件", IconName::File),
    }
}
pub(super) fn artifact_color(kind: &str) -> Rgba {
    rgb(match kind {
        "文件夹" => 0xf59e0b,
        "链接" => 0x3b82f6,
        "图片" => 0x0ea5e9,
        "视频" => 0xf43f5e,
        "音频" => 0xd946ef,
        "代码" => 0x6366f1,
        "数据" => 0x06b6d4,
        "文档" => 0x8b5cf6,
        "表格" => 0x10b981,
        "压缩包" => 0xf97316,
        "字体" => 0x14b8a6,
        "数据库" => 0x0284c7,
        _ => 0x64748b,
    })
}

fn artifact_header(count: usize, c: Colors, more: Option<Button>) -> Div {
    h_flex()
        .gap_2()
        .mb(px(6.))
        .px_1()
        .child(
            Icon::from(IconName::PackageOpen)
                .size(px(16.))
                .text_color(c.muted_fg),
        )
        .child(
            div()
                .flex_1()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .child(text("本轮成果")),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(c.muted_fg)
                .child(text(format!("{} 项", count))),
        )
        .children(more)
}

fn artifact_description(item: &Artifact, (kind, status): (&str, &str), c: Colors) -> Div {
    v_flex()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .truncate()
                .text_sm()
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .child(text(item.display_name.clone())),
        )
        .child(
            div()
                .truncate()
                .text_xs()
                .line_height(px(16.))
                .text_color(c.muted_fg)
                .child(text(kind.to_owned())),
        )
        .child(
            div()
                .mt(px(2.))
                .text_size(px(11.))
                .line_height(px(24.))
                .text_color(if item.status == "available" {
                    c.muted_fg
                } else {
                    c.danger()
                })
                .child(text(status.to_owned())),
        )
}
