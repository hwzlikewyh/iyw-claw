use super::*;
use gpui_kit::{
    assets::IconName,
    component::{tooltip::Tooltip, Icon},
};

const SIZE: f32 = 0.12;
const FORMAT: f32 = 0.09;
const STATUS: f32 = 0.14;
const UPLOADER: f32 = 0.14;
const DATE: f32 = 0.16;
const ACTIONS: f32 = 0.04;
const STATUS_SPIN: Duration = Duration::from_secs(1);

fn label(key: &str) -> &'static str {
    crate::native_language::active_catalog()["Library"][key]
        .as_str()
        .unwrap_or_default()
}

fn column(width: f32) -> Div {
    div().w(relative(width)).min_w_0().flex_shrink_0().px_3()
}

fn actions() -> Div {
    div()
        .min_w(px(40.))
        .w(relative(ACTIONS))
        .px_1()
        .flex()
        .justify_end()
        .flex_shrink_0()
}

pub(super) fn column_headers(cx: &App) -> Div {
    let c = Colors::get(cx);
    h_flex()
        .w_full()
        .flex_shrink_0()
        .h(px(40.))
        .text_xs()
        .text_color(c.muted_fg)
        .bg(c.background)
        .child(
            div()
                .px_3()
                .flex_1()
                .min_w_0()
                .child(text(label("fileName"))),
        )
        .child(column(SIZE).text_right().child(text(label("size"))))
        .child(column(FORMAT).child(text(label("format"))))
        .child(column(STATUS).child(text(label("status"))))
        .child(column(UPLOADER).truncate().child(text(label("uploadedBy"))))
        .child(column(DATE).text_right().child(text(label("updatedAt"))))
        .child(actions().child(text(label("actions"))))
}

pub(super) fn empty(searching: bool, cx: &App) -> Div {
    let (title, hint) = if searching {
        ("noMatches", "changeSearch")
    } else {
        ("emptyFolder", "uploadFirst")
    };
    let muted = Colors::get(cx).muted_fg;
    v_flex()
        .min_h(px(176.))
        .items_center()
        .justify_center()
        .gap_2()
        .px_4()
        .text_center()
        .child(
            Icon::from(IconName::FileText)
                .size(px(24.))
                .text_color(muted),
        )
        .child(div().text_sm().child(text(label(title))))
        .child(div().text_xs().text_color(muted).child(text(label(hint))))
}

impl Library {
    pub(super) fn file_row(&self, i: usize, file: &Value, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let wide = self.layout.table;
        let active = !self.dialog_open;
        let title = file_title((i, file), (wide, active), cx);
        let more = self.file_menu(file, cx);
        let size = file["fileSize"]
            .as_u64()
            .map(format_size)
            .unwrap_or_else(|| "—".into());
        let format = or_dash(field(file, "fileExt")).to_uppercase();
        let name = SharedString::from(or_dash(field(file, "uploadEmployName")).to_owned());
        let date = file_date(file);
        let base = if wide { h_flex() } else { v_flex() };
        let row = base
            .w_full()
            .min_w_0()
            .text_xs()
            .text_color(c.muted_fg)
            .border_t_1()
            .border_color(c.border.opacity(0.5))
            .hover(move |v| v.bg(c.muted.opacity(0.4)));
        if wide {
            return row
                .h(px(56.))
                .flex_shrink_0()
                .child(title)
                .child(column(SIZE).text_right().child(text(size)))
                .child(column(FORMAT).truncate().child(text(format)))
                .child(column(STATUS).child(status(file, c, active)))
                .child(uploader((i, active), name))
                .child(column(DATE).text_right().child(text(date)))
                .child(actions().child(more));
        }
        mobile_row(
            row,
            (title, size, more),
            (
                format,
                status(file, c, active).into_any_element(),
                name,
                date,
            ),
        )
    }
}

fn uploader((index, active): (usize, bool), name: SharedString) -> impl IntoElement {
    column(UPLOADER)
        .id(("library-uploader", index))
        .truncate()
        .child(text(name.clone()))
        .when(active, |cell| {
            cell.tooltip(move |w, cx| Tooltip::new(name.clone()).build(w, cx))
        })
}

fn mobile_row(
    row: Div,
    (title, size, more): (Button, String, AnyElement),
    (format, status, name, date): (String, AnyElement, SharedString, String),
) -> Div {
    row.py_4()
        .gap_2()
        .px_3()
        .child(
            h_flex()
                .items_start()
                .justify_between()
                .min_w_0()
                .gap_3()
                .child(title)
                .child(
                    h_flex()
                        .gap_1()
                        .flex_shrink_0()
                        .child(text(size))
                        .child(more),
                ),
        )
        .child(
            h_flex()
                .gap_x_3()
                .gap_y_2()
                .flex_wrap()
                .child(text(format))
                .child(status)
                .child(div().max_w_full().truncate().child(text(name)))
                .child(text(date)),
        )
}

fn file_title(
    (index, file): (usize, &Value),
    (wide, active): (bool, bool),
    cx: &Context<Library>,
) -> Button {
    let c = Colors::get(cx);
    let id = field(file, "fileId").to_owned();
    let title = SharedString::from(field(file, "fileName").to_owned());
    let hint = title.clone();
    Button::new(("library-file", index))
        .when(wide && active, |button| {
            button.tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
        })
        .accessibility_label(title.clone())
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap_2()
        .justify_start()
        .text_sm()
        .text_color(c.foreground)
        .focus_visible(move |b| b.text_color(c.primary))
        .when(wide, |b| {
            b.px_3().child(
                Icon::from(IconName::FileText)
                    .size(px(16.))
                    .flex_shrink_0()
                    .text_color(c.muted_fg),
            )
        })
        .child(
            div()
                .min_w_0()
                .when(wide, |v| v.truncate())
                .child(text(title)),
        )
        .on_click(cx.listener(move |s, _, w, cx| {
            if let Some(file) = s.files.list.get(index).filter(|v| v["fileId"] == id) {
                s.choose("查看文档", file.clone(), w, cx);
            }
        }))
}

fn or_dash(value: &str) -> &str {
    if value.is_empty() {
        "—"
    } else {
        value
    }
}

fn file_date(file: &Value) -> String {
    let format = if crate::native_language::english() {
        "%-m/%-d/%y, %-I:%M %p"
    } else {
        "%Y/%-m/%-d %H:%M"
    };
    crate::relative_time::local_date_text(field(file, "updatedAt"), format)
        .unwrap_or_else(|| "—".into())
}

pub(super) fn status(file: &Value, colors: Colors, active: bool) -> impl IntoElement {
    let (key, icon, color) = match file["docProcessStatus"].as_i64() {
        Some(1 | 3 | 6) => ("processing", None, colors.muted_fg),
        Some(0) => ("indexed", Some(IconName::Check), colors.muted_fg),
        Some(2) => (
            "processFailed",
            Some(IconName::CircleAlert),
            colors.danger(),
        ),
        _ => (
            "unknownStatus",
            Some(IconName::CircleAlert),
            colors.muted_fg,
        ),
    };
    let glyph = match icon {
        Some(icon) => Icon::from(icon)
            .size(px(14.))
            .flex_shrink_0()
            .into_any_element(),
        None if active => {
            crate::running_badge::spinner(px(14.), color, STATUS_SPIN).into_any_element()
        }
        None => Icon::from(IconName::LoaderCircle)
            .size(px(14.))
            .flex_shrink_0()
            .into_any_element(),
    };
    let id = SharedString::from(format!("library-status-{}", field(file, "fileId")));
    let hint = field(file, "docProcessMessage").trim().to_owned();
    h_flex()
        .id(id)
        .gap(px(6.))
        .text_xs()
        .text_color(color)
        .whitespace_nowrap()
        .role(Role::Status)
        .aria_label(label(key))
        .child(glyph)
        .child(text(label(key)))
        .when(active && !hint.is_empty(), |s| {
            s.tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
        })
}

pub(super) fn format_size(bytes: u64) -> String {
    let mut n = bytes as f64;
    for unit in ["B", "KB", "MB", "GB"] {
        if n < 1024. || unit == "GB" {
            return format!("{} {unit}", (n * 10.).round() / 10.);
        }
        n /= 1024.;
    }
    unreachable!()
}
