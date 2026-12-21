use super::*;
impl UploadDialog {
    pub(super) fn header(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        v_flex()
            .gap_4()
            .child(
                v_flex()
                    .pr_10()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_lg()
                            .line_height(px(28.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(text("上传资料")),
                    )
                    .child(div().text_color(c.muted_fg).child(text(format!(
                        "上传到 {} / {}",
                        if self.target["category"] == 0 {
                            "知识库"
                        } else {
                            "客户库"
                        },
                        field(&self.target, "folderName")
                    )))),
            )
            .child(self.dropzone(cx))
            .child(
                button("upload-format-limits", "查看格式与大小限制", cx)
                    .justify_start()
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.limits = !s.limits;
                        cx.notify();
                    })),
            )
    }
    pub(super) fn upload_row(&self, (index, row): (usize, &UploadFile), cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let summary = self.upload_summary((index, row), cx);
        let progress = (row.progress as f32 / row.size.max(1) as f32).clamp(0., 1.);
        let mut body = v_flex()
            .py_3()
            .gap_2()
            .border_t_1()
            .border_color(c.border)
            .child(summary);
        if matches!(row.phase.as_str(), "receiving" | "uploading") {
            body = body.child(
                h_flex()
                    .gap_3()
                    .child(
                        div().flex_1().h(px(6.)).rounded_full().bg(c.muted).child(
                            div()
                                .w(relative(progress))
                                .h_full()
                                .rounded_full()
                                .bg(c.foreground),
                        ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .child(text(format!("{}%", (progress * 100.).round()))),
                    ),
            );
        }
        if !row.error.is_empty() {
            body = body.child(
                div()
                    .text_xs()
                    .text_color(c.danger())
                    .child(text(row.error.clone())),
            );
        }
        body
    }

    pub(super) fn upload_summary(
        &self,
        (index, row): (usize, &UploadFile),
        cx: &Context<Self>,
    ) -> Div {
        let c = Colors::get(cx);
        let id = row.id.clone();
        let label = if self.running > 0 {
            "取消文件"
        } else {
            "移除文件"
        };
        let name = row.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let hint = name.clone();
        let action = format!("{label}，{name}");
        let phase = match row.phase.as_str() {
            "ready" => "等待上传",
            "receiving" => "传输文件",
            "uploading" => "上传到云端",
            "registering" => "登记文件",
            "complete" => "已提交解析",
            "cancelled" => "已取消",
            "invalid" => "无法上传",
            _ => "上传失败",
        };
        h_flex()
            .gap_3()
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div().id(("upload-name", index)).truncate()
                            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
                            .child(text(name)),
                    )
                    .child(
                        div()
                            .mt_1()
                            .text_xs()
                            .text_color(c.muted_fg)
                            .child(text(format!("{:.1} KB", row.size as f64 / 1024.))),
                    ),
            )
            .child(div().text_xs().text_color(c.muted_fg).child(text(phase)))
            .child(
                c.button(("remove-upload", index), label, Icon::from(IconName::X).size_3p5())
                    .accessibility_label(action)
                    .size_8().rounded_full()
                    .styles(|s| s.disabled(|b| b.opacity(0.45)))
                    .disabled(
                        self.running > 0
                            && matches!(
                                row.phase.as_str(),
                                "complete" | "failed" | "cancelled" | "invalid"
                            ),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| s.remove(&id, cx))),
            )
    }
}
