use super::*;
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{tooltip::Tooltip, Icon},
};

pub(super) fn control(id: &'static str, label: &'static str, icon: IconName) -> Button {
    Button::new(id)
        .accessibility_label(label)
        .flex()
        .items_center()
        .justify_center()
        .size(px(36.))
        .rounded(px(crate::message_image::CARD_RADIUS))
        .text_color(white().opacity(0.7))
        .styles(|s| s.disabled(|s| s.opacity(0.4)))
        .hover(|s| s.bg(white().opacity(0.1)).text_color(white()))
        .focus_visible(|s| s.bg(white().opacity(0.18)).text_color(white()))
        .child(Icon::from(icon).size(px(16.)))
        .tooltip(move |w, cx| Tooltip::new(label).build(w, cx))
}

impl ImageViewer {
    pub(super) fn header(&self, wide: bool, cx: &mut Context<Self>) -> Div {
        let busy = self.rotating.is_some() || self.saving || !self.gallery.ready();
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
                    .id("image-preview-title")
                    .role(Role::Heading)
                    .aria_label(self.title.clone())
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.title.clone()),
            )
            .when_some(self.gallery.counter(), |s, label| {
                s.child(
                    div()
                        .id("gallery-position")
                        .role(Role::Status)
                        .aria_label(label.clone())
                        .text_xs()
                        .text_color(white().opacity(0.45))
                        .child(label),
                )
            })
            .child(self.modes(wide, cx))
            .when(!self.editor.active, |s| {
                s.child(
                    control("rotate-left", "向左旋转", IconName::RotateCcw)
                        .disabled(busy || self.editor.active)
                        .on_click(cx.listener(|v, _, _, cx| v.rotate(-90, cx))),
                )
                .child(
                    control("rotate-right", "向右旋转", IconName::RotateCw)
                        .disabled(busy || self.editor.active)
                        .on_click(cx.listener(|v, _, _, cx| v.rotate(90, cx))),
                )
            })
            .child(
                control("viewer-download", "下载图片", IconName::Download)
                    .disabled(busy)
                    .on_click(cx.listener(|v, _, w, cx| v.export_edit(false, w, cx))),
            )
            .child(
                control("viewer-close", "关闭图片预览", IconName::X)
                    .disabled(self.saving || self.rotating.is_some())
                    .on_click(cx.listener(|v, _, w, cx| v.close(w, cx))),
            )
    }

    pub(super) fn footer(&self, cx: &mut Context<Self>) -> Div {
        let disabled = self.saving || self.rotating.is_some() || !self.gallery.ready();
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
pub(super) fn error_notice(error: String) -> impl IntoElement {
    div()
        .id("image-action-error")
        .role(Role::Alert)
        .aria_label(error.clone())
        .absolute()
        .bottom(px(60.))
        .left_3()
        .right_3()
        .p_2()
        .rounded(px(crate::message_image::CARD_RADIUS))
        .bg(rgb(0x7f1d1d))
        .text_sm()
        .child(error)
}
