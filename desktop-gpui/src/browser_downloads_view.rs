use super::{Item, Status};
use crate::{appearance::Colors, browser_panel::Browser};
use gpui_kit::{
    assets::IconName,
    base::Popover,
    component::{
        button::{Button, ButtonVariants},
        h_flex,
        scroll::ScrollableElement,
        v_flex, Icon, Sizable,
    },
    prelude::FluentBuilder,
    *,
};

const DOWNLOAD_PROGRESS_WIDTH: f32 = 192.;
const DOWNLOAD_SPINNER_PERIOD: std::time::Duration = std::time::Duration::from_millis(900);
const BYTES_PER_UNIT: f64 = 1024.;
const DOWNLOAD_LIST_HEIGHT: f32 = 288.;

pub(crate) fn panel(
    items: Vec<Item>,
    owner: WeakEntity<Browser>,
    cx: &Context<Browser>,
) -> impl IntoElement {
    let colors = Colors::get(cx);
    let animate = !cx.reduce_motion();
    let active = items.iter().any(|item| item.status == Status::InProgress);
    let toggled = owner.clone();
    Popover::new("browser-download-list")
        .on_open_change(move |open, _, cx| {
            let _ = toggled.update(cx, |browser, cx| browser.downloads_open(*open, cx));
        })
        .anchor(Anchor::TopRight)
        .trigger(
            Button::new("browser-download-trigger")
                .ghost()
                .small()
                .size_7()
                .icon(Icon::new(IconName::Download).size(px(14.)))
                .when(active, |button| {
                    button.relative().child(
                        div()
                            .absolute()
                            .top(px(2.))
                            .right(px(2.))
                            .size(px(6.))
                            .rounded_full()
                            .bg(colors.primary),
                    )
                })
                .accessibility_label("下载列表")
                .tooltip("下载列表"),
        )
        .content(move |_, _, _| download_list(&items, owner.clone(), colors, animate))
}

fn download_list(items: &[Item], owner: WeakEntity<Browser>, colors: Colors, animate: bool) -> Div {
    let mut rows = v_flex()
        .w(rems(20.))
        .max_h(px(DOWNLOAD_LIST_HEIGHT))
        .overflow_y_scrollbar();
    if items.is_empty() {
        rows = rows
            .items_center()
            .justify_center()
            .py_8()
            .text_sm()
            .text_color(colors.muted_fg)
            .child("暂无下载");
    } else {
        for item in items {
            rows = rows.child(download_row(item, owner.clone(), colors, animate));
        }
    }
    v_flex()
        .w(rems(20.))
        .max_h(px(DOWNLOAD_LIST_HEIGHT + 36.))
        .rounded(rems(0.75))
        .border_1()
        .border_color(colors.border)
        .bg(colors.panel)
        .shadow_lg()
        .child(
            div()
                .border_b_1()
                .border_color(colors.border)
                .px_3()
                .py_2()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child("下载列表"),
        )
        .child(rows)
}

fn progress_parts(
    item: &Item,
    colors: Colors,
    animate: bool,
) -> (String, Option<AnyElement>, Option<Div>) {
    let status = match item.status {
        Status::InProgress => item.total_bytes.map_or_else(
            || format!("正在下载 · {}", bytes(item.received_bytes)),
            |total| format!("{} / {}", bytes(item.received_bytes), bytes(total)),
        ),
        Status::Completed => format!("下载完成 · {}", bytes(item.received_bytes)),
        Status::Cancelled => "已取消".into(),
        Status::Failed => "下载失败".into(),
    };
    let indeterminate =
        (item.status == Status::InProgress && item.total_bytes.is_none()).then(|| {
            if animate {
                crate::running_badge::spinner(px(12.), colors.muted_fg, DOWNLOAD_SPINNER_PERIOD)
                    .into_any_element()
            } else {
                Icon::from(IconName::LoaderCircle).size_3().text_color(colors.muted_fg)
                    .into_any_element()
            }
        });
    let progress = item.total_bytes.filter(|total| *total > 0).map(|total| {
        let width = DOWNLOAD_PROGRESS_WIDTH * item.received_bytes.min(total) as f32 / total as f32;
        div()
            .h(px(3.))
            .w(px(DOWNLOAD_PROGRESS_WIDTH))
            .rounded_full()
            .bg(colors.muted)
            .child(
                div()
                    .h_full()
                    .w(px(width))
                    .rounded_full()
                    .bg(colors.primary),
            )
    });
    (status, indeterminate, progress)
}

fn download_row(item: &Item, owner: WeakEntity<Browser>, colors: Colors, animate: bool) -> Div {
    let (status, indeterminate, progress) = progress_parts(item, colors, animate);
    let actions = download_actions(item, owner);
    h_flex()
        .w_full()
        .min_w_0()
        .gap_2()
        .border_b_1()
        .border_color(colors.border.opacity(0.5))
        .px_3()
        .py_2()
        .child(
            h_flex()
                .min_w_0()
                .flex_1()
                .gap_2()
                .child(
                    Icon::from(IconName::Download)
                        .size(px(16.))
                        .text_color(colors.muted_fg),
                )
                .child(
                    v_flex()
                        .min_w_0()
                        .flex_1()
                        .gap_1()
                        .child(div().truncate().text_xs().child(item.filename.clone()))
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1()
                                .text_xs()
                                .text_color(colors.muted_fg)
                                .children(indeterminate)
                                .child(status),
                        )
                        .children(progress),
                ),
        )
        .child(actions)
}

fn download_actions(item: &Item, owner: WeakEntity<Browser>) -> Div {
    let actions = h_flex().gap_1();
    match item.status {
        Status::InProgress => {
            let id = item.id;
            actions.child(
                Button::new(("browser-download-cancel", id))
                    .ghost()
                    .small()
                    .icon(IconName::Close)
                    .accessibility_label("取消下载")
                    .tooltip("取消下载")
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |browser, cx| browser.cancel_download(id, cx));
                    }),
            )
        }
        Status::Completed => {
            let id = item.id;
            let open_owner = owner.clone();
            let reveal_owner = owner;
            actions
                .child(
                    Button::new(("browser-download-open", id))
                        .ghost()
                        .small()
                        .icon(IconName::ExternalLink)
                        .accessibility_label("打开文件")
                        .tooltip("打开文件")
                        .on_click(move |_, _, cx| {
                            let _ =
                                open_owner.update(cx, |browser, cx| browser.open_download(id, cx));
                        }),
                )
                .child(
                    Button::new(("browser-download-reveal", id))
                        .ghost()
                        .small()
                        .icon(IconName::FolderOpen)
                        .accessibility_label("定位文件")
                        .tooltip("定位文件")
                        .on_click(move |_, _, cx| {
                            let _ = reveal_owner
                                .update(cx, |browser, cx| browser.reveal_download(id, cx));
                        }),
                )
        }
        Status::Cancelled | Status::Failed => actions,
    }
}

fn bytes(value: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut amount = value as f64;
    let mut unit = 0;
    while amount >= BYTES_PER_UNIT && unit < UNITS.len() - 1 {
        amount /= BYTES_PER_UNIT;
        unit += 1;
    }
    if unit == 0 {
        format!("{value} B")
    } else {
        format!("{amount:.1} {}", UNITS[unit])
    }
}
