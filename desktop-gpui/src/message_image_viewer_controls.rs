use super::*;
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{tooltip::Tooltip, Icon},
};

fn control(id: &'static str, label: &'static str, icon: IconName) -> Button {
    Button::new(id)
        .accessibility_label(label)
        .flex()
        .items_center()
        .justify_center()
        .size(px(36.))
        .rounded(px(crate::message_image::CARD_RADIUS))
        .text_color(white().opacity(0.7))
        .hover(|s| s.bg(white().opacity(0.1)).text_color(white()))
        .focus_visible(|s| s.bg(white().opacity(0.18)).text_color(white()))
        .child(Icon::from(icon).size(px(16.)))
        .tooltip(move |w, cx| Tooltip::new(label).build(w, cx))
}

impl ImageViewer {
    pub(super) fn header(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.rotating.is_some() || self.saving;
        h_flex()
            .h(px(56.))
            .flex_shrink_0()
            .px_3()
            .gap_2()
            .border_b_1()
            .border_color(white().opacity(0.08))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.title.clone()),
            )
            .child(
                control("rotate-left", "向左旋转", IconName::RotateCcw)
                    .disabled(busy)
                    .on_click(cx.listener(|v, _, _, cx| v.rotate(-90, cx))),
            )
            .child(
                control("rotate-right", "向右旋转", IconName::RotateCw)
                    .disabled(busy)
                    .on_click(cx.listener(|v, _, _, cx| v.rotate(90, cx))),
            )
            .child(
                control("viewer-download", "下载图片", IconName::Download)
                    .disabled(busy)
                    .on_click(cx.listener(|v, _, _, cx| v.download(cx))),
            )
            .child(
                control("viewer-close", "关闭图片预览", IconName::X)
                    .on_click(cx.listener(|v, _, w, cx| v.close(w, cx))),
            )
    }

    pub(super) fn footer(&self, cx: &mut Context<Self>) -> Div {
        let disabled = self.saving || self.rotating.is_some();
        let toolbar = h_flex()
            .h(px(40.))
            .w(px(184.))
            .justify_center()
            .p_1()
            .rounded(px(crate::message_image::CARD_RADIUS))
            .bg(rgb(0x18181b))
            .border_1()
            .border_color(white().opacity(0.1))
            .child(
                control("zoom-out", "缩小", IconName::ZoomOut)
                    .disabled(disabled || self.zoom <= ZOOM_MIN)
                    .on_click(cx.listener(|v, _, _, cx| v.zoom_to(v.zoom - ZOOM_STEP, cx))),
            )
            .child(
                Button::new("zoom-level")
                    .accessibility_label(format!("缩放比例 {}%", (self.zoom * 100.).round()))
                    .w(px(48.))
                    .h(px(32.))
                    .text_xs()
                    .child(format!("{}%", (self.zoom * 100.).round()))
                    .disabled(disabled)
                    .on_click(cx.listener(|v, _, _, cx| v.zoom_to(1., cx))),
            )
            .child(
                control("zoom-fit", "适应窗口", IconName::Scan)
                    .disabled(disabled || self.zoom == 1.)
                    .on_click(cx.listener(|v, _, _, cx| v.zoom_to(1., cx))),
            )
            .child(
                control("zoom-in", "放大", IconName::ZoomIn)
                    .disabled(disabled || self.zoom >= ZOOM_MAX)
                    .on_click(cx.listener(|v, _, _, cx| v.zoom_to(v.zoom + ZOOM_STEP, cx))),
            );
        h_flex()
            .justify_center()
            .h(px(56.))
            .flex_shrink_0()
            .p_2()
            .border_t_1()
            .border_color(white().opacity(0.08))
            .child(toolbar)
    }
}
