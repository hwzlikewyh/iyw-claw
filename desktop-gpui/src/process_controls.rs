use super::*;
use gpui_kit::assets::IconName;
use gpui_kit::base::Button;

pub(crate) fn fold_button(id: impl Into<ElementId>, name: &str, cx: &App) -> Button {
    let colors = crate::appearance::Colors::get(cx);
    Button::new(id)
        .accessibility_label(name.to_owned())
        .flex()
        .items_center()
        .justify_start()
        .gap(px(5.))
        .min_h(px(28.))
        .py(px(4.))
        .rounded(px(4.))
        .text_xs()
        .text_color(colors.muted_fg)
        .cursor_pointer()
        .hover(move |s| s.bg(colors.muted).text_color(colors.foreground))
        .focus_visible(move |s| s.bg(colors.muted).text_color(colors.foreground))
}

pub(super) fn row_button(row: &Row, index: usize, live: bool, window: &Window, cx: &App) -> Button {
    if row.data.thinking() {
        return super::reasoning::header(row, index, window, cx);
    }
    let details = row.data.expandable();
    let state = match row.data.status.as_str() {
        "failed" => Some(("失败", IconName::CircleAlert, rgb(0xb42318).into())),
        "pending" | "in_progress" if live => {
            Some(("进行中", IconName::LoaderCircle, cx.theme().primary))
        }
        "pending" | "in_progress" => Some(("等待处理", IconName::Clock3, rgb(0xa16207).into())),
        _ => None,
    };
    let title = if live && row.data.status == "in_progress" {
        format!("正在{}", row.data.title)
    } else {
        row.data.title.clone()
    };
    let accessible = state.as_ref().map_or_else(
        || format!("{title} · 已完成"),
        |(status, _, _)| format!("{title} · {status}"),
    );
    let mut button = fold_button(("tool-step", index), &accessible, cx)
        .justify_start()
        .w_full()
        .px_0()
        .h_auto()
        .min_h(px(if f32::from(window.viewport_size().width) <= 640. {
            44.
        } else {
            28.
        }))
        .gap(px(7.))
        .py(px(2.))
        .text_sm()
        .disabled(!details)
        .child(Icon::from(row.data.icon()).size(px(14.)))
        .child(div().min_w_0().line_height(relative(1.55)).child(title))
        .when(details, |button| button.child(row.fold.arrow(13.)));
    // 用户要求过程列表不显示失败标记；保留内部状态供诊断与收纳规则使用。
    if let Some((label, name, color)) = state.filter(|(label, _, _)| *label != "失败") {
        let icon = Icon::from(name).size(px(13.)).text_color(color);
        let glyph = if label == "进行中" && window.is_visible() && !cx.reduce_motion() {
            icon.with_animation(
                ("tool-working", index),
                Animation::new(Duration::from_millis(1800)).repeat(),
                |icon, phase| icon.transform(Transformation::rotate(percentage(phase))),
            )
            .into_any_element()
        } else {
            icon.into_any_element()
        };
        button = button.child(
            h_flex()
                .ml_auto()
                .gap_1()
                .text_xs()
                .text_color(color)
                .child(glyph)
                .child(label),
        );
    }
    button
}
