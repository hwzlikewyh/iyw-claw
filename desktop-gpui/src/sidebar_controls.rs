use crate::dialog_controls::{font, text};
use gpui_kit::base::Button;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn icon(data: &'static [u8], size: f32) -> Icon {
    Icon::default().data(data).size(px(size))
}
impl crate::appearance::Colors {
    pub fn button(
        self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        glyph: Icon,
    ) -> Button {
        let label = label.into();
        Button::new(id)
            .accessibility_label(label)
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.))
            .rounded(px(8.))
            .text_color(self.muted_fg)
            .hover(move |s| s.bg(self.muted).text_color(self.foreground))
            .child(glyph)
    }
    pub fn nav(
        self,
        id: impl Into<ElementId>,
        label: &'static str,
        variant: (Icon, bool, bool),
    ) -> Button {
        let (glyph, compact, primary) = variant;
        let color = if primary {
            rgb(0xeff6ff).into()
        } else {
            self.foreground.opacity(0.7)
        };
        let control = Button::new(id)
            .accessibility_label(label)
            .relative()
            .flex()
            .items_center()
            .w_full()
            .h(px(if primary { 40. } else { 36. }))
            .px(px(12.))
            .gap(px(10.))
            .rounded(px(8.))
            .font(font())
            .text_size(rems(0.8125))
            .line_height(relative(1.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .child(glyph);
        let control = if compact {
            control.size(px(36.)).px_0().justify_center()
        } else {
            control
                .justify_start()
                .child(div().min_w_0().truncate().child(text(label)))
        };
        control
            .when(primary, |s| s.bg(self.primary))
            .hover(move |s| {
                if primary {
                    s.bg(self.primary.opacity(0.9))
                } else {
                    s.bg(self.muted.opacity(0.7)).text_color(self.foreground)
                }
            })
    }
    pub fn project_action(self, id: &'static str, label: &'static str, icon: Icon) -> Button {
        Button::new(id)
            .accessibility_label(label)
            .flex()
            .items_center()
            .justify_center()
            .min_w_0()
            .h(px(32.))
            .px(px(4.))
            .py(px(4.))
            .gap(px(4.))
            .rounded(px(8.))
            .border_1()
            .border_color(self.border)
            .bg(self.field())
            .font(font())
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.foreground)
            .child(icon)
            .child(text(label))
            .hover(move |s| s.bg(self.muted))
    }
}
