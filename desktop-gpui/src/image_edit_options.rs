use super::toolbar::button;
use super::*;
use gpui_kit::{assets::IconName, base::Button, component::popover::Popover};

impl ImageViewer {
    pub(super) fn options_trigger(
        &self,
        (id, label, icon, kind): (&'static str, &'static str, IconName, &'static str),
        busy: bool,
        cx: &Context<Self>,
    ) -> Popover {
        let owner = cx.weak_entity();
        let content = owner.clone();
        Popover::new(id)
            .anchor(Anchor::BottomLeft)
            .offset(px(10.))
            .appearance(false)
            .open(self.style_menu == Some(kind))
            .trigger(button(id, label, icon).disabled(busy))
            .on_open_change(move |open, _, cx| {
                let _ = owner.update(cx, |v, cx| {
                    v.style_menu = if *open { Some(kind) } else { None };
                    cx.notify();
                });
            })
            .content(move |_, _, cx| {
                content
                    .update(cx, |v, cx| v.edit_menu(cx))
                    .unwrap_or_else(|_| div())
            })
    }

    pub(crate) fn edit_menu(&self, cx: &mut Context<Self>) -> Div {
        let mut menu = h_flex()
            .gap_2()
            .p_2()
            .rounded(px(crate::message_image::CARD_RADIUS))
            .bg(rgb(0x18181b))
            .border_1()
            .border_color(white().opacity(0.1));
        match self.style_menu {
            Some("color") => {
                menu = self.color_options(menu, cx);
            }
            Some("stroke") => {
                menu = self.stroke_options(menu, cx);
            }
            Some("clear") => {
                menu = menu.child(
                    Button::new("edit-clear")
                        .accessibility_label("清除全部编辑")
                        .px_2()
                        .py_1()
                        .text_sm()
                        .text_color(rgb(0xff6467))
                        .child("清除全部编辑")
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.editor.clear();
                            v.style_menu = None;
                            cx.notify();
                        })),
                )
            }
            _ => {}
        }
        menu
    }

    fn color_options(&self, mut menu: Div, cx: &mut Context<Self>) -> Div {
        for color in model::COLORS {
            menu = menu.child(
                Button::new(("edit-color", color as usize))
                    .accessibility_label(format!("选择颜色 #{color:06x}"))
                    .size(px(28.))
                    .rounded_full()
                    .bg(rgb(color))
                    .border_2()
                    .border_color(if self.editor.color == color {
                        white()
                    } else {
                        white().opacity(0.3)
                    })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.editor.color = color;
                        v.style_menu = None;
                        cx.notify();
                    })),
            );
        }
        menu
    }

    fn stroke_options(&self, mut menu: Div, cx: &mut Context<Self>) -> Div {
        for width in model::WIDTHS {
            menu = menu.child(
                Button::new(("edit-width", width as usize))
                    .accessibility_label(format!("线条粗细 {width}"))
                    .size(px(36.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.))
                    .when(self.editor.width == width, |s| s.bg(white().opacity(0.14)))
                    .child(div().w(px(20.)).h(px(width)).rounded_full().bg(white()))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.editor.width = width;
                        v.style_menu = None;
                        cx.notify();
                    })),
            );
        }
        menu
    }

    pub(crate) fn modes(&self, wide: bool, cx: &mut Context<Self>) -> Div {
        let busy = self.saving || self.rotating.is_some() || !self.gallery.ready();
        let mut group = h_flex()
            .h(px(36.))
            .p(px(2.))
            .rounded(px(crate::message_image::CARD_RADIUS))
            .bg(white().opacity(0.08));
        for (active, id, label, icon) in [
            (false, "mode-view", "查看", IconName::Eye),
            (true, "mode-edit", "标注", IconName::PencilLine),
        ] {
            group = group.child(
                button(id, label, icon)
                    .rounded(px(5.))
                    .when(wide, |s| s.w(px(76.)).gap(px(6.)).text_xs().child(label))
                    .disabled(busy)
                    .when(self.editor.active == active, |s| {
                        s.bg(white().opacity(0.14)).text_color(white())
                    })
                    .on_click(cx.listener(move |v, _, w, cx| v.toggle_editor(active, w, cx))),
            );
        }
        group
    }
}
