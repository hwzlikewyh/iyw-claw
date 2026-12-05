use super::super::actions::dialog::view::action_button;
use super::*;
use crate::dialog_controls::Metrics;
use gpui_kit::{assets::IconName, component::Icon};

#[path = "library_upload_parts.rs"]
mod parts;

impl Render for UploadDialog {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let mut body = v_flex()
            .relative()
            .w_full()
            .p(px(if w.viewport_size().width < px(640.) {
                16.
            } else {
                24.
            }))
            .gap_4()
            .font(crate::dialog_controls::font())
            .text_sm()
            .text_color(c.foreground);
        body = body.child(self.header(cx));
        if self.limits {
            body=body.child(div().text_xs().line_height(px(20.)).text_color(c.muted_fg)
            .child(text("文档：PDF ≤1 GB，Word / EPUB / HTML ≤350 MB，PPT ≤200 MB，文本 / Markdown / VTT ≤10 MB。\n表格：CSV / XLSX / JSONL / BITABLE ≤1 GB。\n图片：≤8 MB，宽高 10–6000 像素。视频：≤512 MB。音频暂不支持。")));
        }
        body = body.child(
            div()
                .text_xs()
                .text_color(c.muted_fg)
                .child(text(if self.validating {
                    "正在检查文件…".into()
                } else {
                    format!("已选择 {} / 10 个文件", self.rows.len())
                })),
        );
        let mut rows = v_flex();
        for (i, row) in self.rows.iter().enumerate() {
            rows = rows.child(self.upload_row((i, row), cx));
        }
        if !self.rows.is_empty() {
            body = body.child(
                div()
                    .id("upload-queue")
                    .max_h(px(336.).min(w.viewport_size().height * 0.4))
                    .overflow_y_scroll()
                    .child(rows),
            );
        }
        if !self.error.is_empty() {
            body = body.child(div().text_color(c.danger()).child(text(self.error.clone())));
        }
        body = body.child(
            div()
                .text_xs()
                .line_height(px(20.))
                .text_color(c.muted_fg)
                .child(text(
                    "资料保存到云端，解析完成后可用于知识库检索。上传不会自动改变当前对话的已选检索范围。",
                )),
        );
        body = body.child(self.footer(w, cx)).child(
            Button::new("close-library-upload")
                .accessibility_label("关闭上传弹窗")
                .absolute()
                .right_4()
                .top_4()
                .size(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .child(Icon::from(IconName::X).size(px(16.)))
                .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
        );
        v_flex().min_h_0().child(
            div()
                .id("upload-dialog-scroll")
                .max_h(w.viewport_size().height - px(32.))
                .overflow_y_scroll()
                .child(body),
        )
    }
}
impl UploadDialog {
    fn dropzone(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        Button::new("choose-library-upload")
            .accessibility_label("选择文件")
            .w_full()
            .py_6()
            .px_4()
            .rounded(px(7.))
            .border_1()
            .border_dashed()
            .border_color(c.border)
            .flex()
            .flex_col()
            .h_auto()
            .items_center()
            .gap_2()
            .disabled(self.running > 0 || self.validating)
            .hover(move |b| b.bg(c.muted.opacity(0.5)))
            .child(
                Icon::default()
                    .data(include_bytes!("../assets/dialog/Upload.svg"))
                    .size(px(20.))
                    .text_color(c.muted_fg),
            )
            .child(text("点击选择文件，或拖拽文件到这里"))
            .child(
                div()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(text("支持文档、图片和视频，每批最多 10 个文件。")),
            )
            .on_drop(
                cx.listener(|s, paths: &ExternalPaths, _, cx| s.add(paths.paths().to_vec(), cx)),
            )
            .on_click(cx.listener(|s, _, w, cx| s.pick(w, cx)))
    }
    fn footer(&self, w: &Window, cx: &Context<Self>) -> Div {
        let busy = self.running > 0;
        let eligible = self
            .rows
            .iter()
            .any(|r| matches!(r.phase.as_str(), "ready" | "failed"));
        let retry = self.rows.iter().any(|r| r.phase == "failed");
        let submit = action_button(
            "start-library-upload",
            if busy {
                "上传中…"
            } else if retry {
                "重试失败文件"
            } else {
                "开始上传"
            },
            1,
            cx,
        )
        .bg(Colors::get(cx).foreground)
        .disabled(!eligible || busy || self.validating)
        .on_click(cx.listener(|s, _, _, cx| s.start(cx)));
        h_flex()
            .flex_wrap()
            .justify_between()
            .gap_3()
            .border_t_1()
            .border_color(Colors::get(cx).border)
            .pt_4()
            .child(
                button("clear-upload-queue", "清空队列", cx)
                    .disabled(busy || self.validating || self.rows.is_empty())
                    .on_click(cx.listener(|s, _, _, cx| {
                        let ids = s.rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
                        for id in ids {
                            s.remove(&id, cx);
                        }
                        s.error.clear();
                        cx.notify();
                    })),
            )
            .child(
                Metrics(1.)
                    .footer(w)
                    .child(
                        action_button(
                            "cancel-library-upload",
                            if busy { "取消并关闭" } else { "关闭" },
                            0,
                            cx,
                        )
                        .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
                    )
                    .child(submit),
            )
    }
}
