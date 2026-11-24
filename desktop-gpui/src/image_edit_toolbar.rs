use super::*;
use gpui_kit::{assets::IconName, base::Button};

pub(super) fn button(id: &'static str, label: &'static str, icon: IconName) -> Button {
    super::super::controls::control(id, label, icon)
        .size(px(32.))
        .flex_shrink_0()
}
const TOOLS: [(Tool, &str, &str, IconName); 7] = [
    (Tool::Select, "tool-select", "选择", IconName::MousePointer2),
    (Tool::Crop, "tool-crop", "裁剪", IconName::Crop),
    (Tool::Rectangle, "tool-rect", "矩形", IconName::Square),
    (Tool::Ellipse, "tool-ellipse", "椭圆", IconName::Circle),
    (Tool::Arrow, "tool-arrow", "箭头", IconName::ArrowUpRight),
    (Tool::Freehand, "tool-freehand", "画笔", IconName::Pencil),
    (Tool::Text, "tool-text", "文字", IconName::Type),
];

impl ImageViewer {
    pub(crate) fn edit_footer(&self, wide: bool, cx: &mut Context<Self>) -> Div {
        let busy = self.saving || self.rotating.is_some();
        let mut tools = h_flex().gap_1().px(px(6.)).h_full();
        for (tool, id, label, icon) in TOOLS {
            tools = tools.child(
                button(id, label, icon)
                    .disabled(busy)
                    .when(self.editor.tool == tool, |s| {
                        s.bg(white().opacity(0.14)).text_color(white())
                    })
                    .on_click(cx.listener(move |v, _, w, cx| {
                        v.finish_text(w, cx);
                        v.edit_up(cx);
                        v.editor.choose(tool);
                        v.style_menu = None;
                        cx.notify();
                    })),
            );
        }
        let styled = self.style_controls(tools, busy, cx);
        let tools = self.history_controls(styled, busy, cx);
        let actions = self.edit_actions((wide, busy), cx);
        Self::editor_bar(tools, actions)
    }

    fn editor_bar(tools: Div, actions: Div) -> Div {
        h_flex()
            .justify_center()
            .h(px(60.))
            .flex_shrink_0()
            .p_2()
            .border_t_1()
            .border_color(white().opacity(0.08))
            .child(
                h_flex()
                    .h(px(44.))
                    .min_w_0()
                    .max_w_full()
                    .overflow_hidden()
                    .rounded(px(crate::message_image::CARD_RADIUS))
                    .border_1()
                    .border_color(white().opacity(0.1))
                    .bg(rgb(0x18181b))
                    .child(
                        div()
                            .id("image-editor-tools")
                            .min_w_0()
                            .flex_1()
                            .h_full()
                            .overflow_x_scroll()
                            .child(tools),
                    )
                    .child(actions),
            )
    }

    fn edit_actions(&self, (wide, busy): (bool, bool), cx: &mut Context<Self>) -> Div {
        h_flex()
            .flex_shrink_0()
            .gap_1()
            .px(px(6.))
            .border_l_1()
            .border_color(white().opacity(0.1))
            .child(
                button("edit-send", "发送到对话", IconName::MessageSquarePlus)
                    .when(wide, |s| {
                        s.w_auto().px_2().gap(px(6.)).text_xs().child("发送到对话")
                    })
                    .disabled(busy)
                    .bg(rgb(0x155dfc))
                    .text_color(white())
                    .on_click(cx.listener(|v, _, w, cx| v.export_edit(true, w, cx))),
            )
            .child(
                button("edit-done", "完成标注", IconName::Eye)
                    .when(wide, |s| {
                        s.w_auto().px_2().gap(px(6.)).text_xs().child("完成")
                    })
                    .disabled(busy)
                    .bg(white().opacity(0.12))
                    .on_click(cx.listener(|v, _, w, cx| v.toggle_editor(false, w, cx))),
            )
    }
    fn style_controls(&self, mut tools: Div, busy: bool, cx: &mut Context<Self>) -> Div {
        if matches!(self.editor.tool, Tool::Select | Tool::Crop) {
            return tools;
        }
        for (id, label, icon, menu) in [
            ("edit-color", "标注颜色", IconName::Palette, "color"),
            (
                "edit-stroke",
                "线条粗细",
                IconName::SlidersHorizontal,
                "stroke",
            ),
        ] {
            tools = tools.child(self.options_trigger((id, label, icon, menu), busy, cx));
        }
        tools
    }

    fn history_controls(&self, tools: Div, busy: bool, cx: &mut Context<Self>) -> Div {
        tools
            .child(
                button("edit-undo", "撤销", IconName::Undo2)
                    .disabled(busy || !self.editor.can_undo())
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.editor.undo();
                        cx.notify();
                    })),
            )
            .child(
                button("edit-redo", "重做", IconName::Redo2)
                    .disabled(busy || !self.editor.can_redo())
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.editor.redo();
                        cx.notify();
                    })),
            )
            .child(
                button("edit-delete", "删除选中标注", IconName::Trash)
                    .disabled(busy || self.editor.selected.is_none())
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.editor.remove_selected();
                        cx.notify();
                    })),
            )
            .child(self.options_trigger(
                ("edit-more", "更多编辑操作", IconName::Ellipsis, "clear"),
                busy || !self.editor.modified(),
                cx,
            ))
            .child(
                button("edit-zoom-out", "缩小", IconName::ZoomOut)
                    .disabled(busy || self.zoom <= ZOOM_MIN)
                    .on_click(cx.listener(|v, _, _, cx| v.zoom_to(v.zoom - ZOOM_STEP, cx))),
            )
            .child(
                button("edit-fit", "适应窗口", IconName::Scan)
                    .disabled(busy || self.zoom == 1.)
                    .on_click(cx.listener(|v, _, _, cx| v.zoom_to(1., cx))),
            )
            .child(
                button("edit-zoom-in", "放大", IconName::ZoomIn)
                    .disabled(busy || self.zoom >= ZOOM_MAX)
                    .on_click(cx.listener(|v, _, _, cx| v.zoom_to(v.zoom + ZOOM_STEP, cx))),
            )
    }
}
