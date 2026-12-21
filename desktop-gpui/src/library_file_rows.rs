use super::*;
use gpui_kit::{assets::IconName, component::Icon};

pub(super) fn column_headers(cx: &App) -> Div {
    let mut row = h_flex()
        .w_full()
        .h(px(40.))
        .px_3()
        .gap_2()
        .text_xs()
        .text_color(Colors::get(cx).muted_fg)
        .child(div().flex_1().child(text("名称")));
    for (name, width) in [
        ("大小", 72.),
        ("格式", 52.),
        ("解析状态", 88.),
        ("上传人", 106.),
        ("更新时间", 126.),
        ("操作", 36.),
    ] {
        row = row.child(div().w(px(width)).child(text(name)));
    }
    row
}
impl Library {
    pub(super) fn file_row(&self, i: usize, file: &Value, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let details = file.clone();
        let status = match file["docProcessStatus"].as_i64() {
            Some(1 | 3 | 6) => "解析中",
            Some(0) => "已就绪",
            Some(2) => "解析失败",
            _ => "状态未知",
        };
        let size = file["fileSize"]
            .as_u64()
            .map(format_size)
            .unwrap_or_else(|| "—".into());
        let name = field(file, "fileName");
        let hint=name.to_owned();
        let title = Button::new(("library-file", i))
            .tooltip(move|w,cx|gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w,cx))
            .accessibility_label(name.to_owned())
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_2()
            .justify_start()
            .text_sm()
            .when(self.width >= px(1280.), |b| {
                b.child(Icon::from(IconName::FileText).size(px(16.)))
            })
            .child(div().min_w_0().truncate().child(text(name.to_owned())))
            .on_click(cx.listener(move |s, _, w, cx| s.choose("查看文档", details.clone(), w, cx)));
        let more = self.file_menu(file, cx);
        let date = crate::relative_time::local_date_text(field(file, "updatedAt"), "%Y-%m-%d %H:%M")
            .unwrap_or_else(|| "—".into());
        let meta = [
            (field(file, "fileExt").to_uppercase(), 52.),
            (status.to_owned(), 88.),
            (field(file, "uploadEmployName").to_owned(), 106.),
            (date, 126.),
        ];
        let base = h_flex()
            .px_3()
            .w_full()
            .min_w_0()
            .gap_2()
            .text_xs()
            .text_color(c.muted_fg);
        if self.width >= px(1280.) {
            let mut row = base
                .hover(move|v|v.bg(c.muted.opacity(0.4)))
                .h(px(56.))
                .border_t_1()
                .border_color(c.border)
                .child(title.text_color(c.foreground))
                .child(div().w(px(72.)).child(text(size)));
            for (v, width) in meta {
                row = row.child(div().w(px(width)).truncate().child(text(v)));
            }
            return row.child(more);
        }
        let mut line = h_flex()
            .px_3()
            .gap_3()
            .flex_wrap()
            .text_xs()
            .text_color(c.muted_fg);
        for (value, _) in meta {
            line = line.child(text(if value.is_empty() {
                "—".into()
            } else {
                value
            }));
        }
        v_flex()
            .w_full()
            .hover(move|v|v.bg(c.muted.opacity(0.4)))
            .py_3()
            .gap_1()
            .border_t_1()
            .border_color(c.border)
            .child(
                base.child(title.text_color(c.foreground))
                    .child(text(size))
                    .child(more),
            )
            .child(line)
    }
}
fn format_size(bytes: u64) -> String {
    let mut n = bytes as f64;
    for unit in ["B", "KB", "MB", "GB"] {
        if n < 1024. || unit == "GB" {
            return format!("{} {unit}", (n * 10.).round() / 10.);
        }
        n /= 1024.;
    }
    unreachable!()
}
