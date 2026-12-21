use crate::dialog_controls::{font, text};
use gpui_kit::base::Button;
use gpui_kit::component::{tooltip::Tooltip, Icon};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

const ACTION_PADDING: f32 = 12.;
const ACTION_GAP: f32 = 10.;
const PROJECT_BORDER: f32 = 1.;
pub const TREE_INDENT: f32 = 28.;
pub const TREE_ICON: f32 = 14.;

pub fn icon(data: &'static [u8], size: f32) -> Icon {
    Icon::default().data(data).size(px(size))
}
pub fn fold_arrow((key, folded): (ElementId, bool), w: &mut Window, cx: &mut App) -> Icon {
    use gpui_kit::base::motion::{transition, Easing, Transition};
    use std::time::Duration;
    const QUARTER_TURN: f32 = 0.25;
    let target = if folded { 0. } else { QUARTER_TURN };
    let duration = if w.is_visible() && !cx.reduce_motion() { Duration::from_millis(200) } else { Duration::ZERO };
    let ease = Transition::new(duration).ease(|t| Easing::EaseOut.sample(t));
    let angle = transition(key, target, ease, w, cx);
    icon(include_bytes!("../assets/dialog/ChevronRight.svg"), 12.)
        .transform(Transformation::rotate(percentage(angle)))
}
impl crate::appearance::Colors {
    pub fn section_heading(self, label: &'static str, arrow: Icon) -> Button {
        Button::new(label)
            .accessibility_label(label)
            .flex()
            .items_center()
            .justify_start()
            .w_full()
            .h(px(32.))
            .px(px(8.))
            .gap(px(6.))
            .rounded(px(10.))
            .text_size(rems(0.6875))
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.muted_fg)
            .child(arrow)
            .child(text(label))
            .hover(move |s| s.bg(self.muted.opacity(0.5)).text_color(self.foreground))
            .focus_visible(move |s| s.bg(self.muted).text_color(self.foreground))
    }
    pub fn button(
        self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        glyph: Icon,
    ) -> Button {
        let label = label.into();
        Button::new(id)
            .accessibility_label(label.clone())
            .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.))
            .rounded(px(8.))
            .text_color(self.muted_fg)
            .hover(move |s| s.bg(self.muted).text_color(self.foreground))
            .active(move |s| s.bg(self.primary.opacity(0.12)).text_color(self.primary_text()))
            .focus_visible(move |s| s.bg(self.muted).text_color(self.primary_text()))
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
            .px(px(ACTION_PADDING))
            .gap(px(ACTION_GAP))
            .rounded(px(8.))
            .font(font())
            .text_size(rems(0.8125))
            .line_height(relative(1.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .child(glyph);
        let control = control.tooltip(move |w, cx| Tooltip::new(label).build(w, cx));
        let control = if compact {
            control.size(px(36.)).px_0().justify_center()
        } else {
            control
                .justify_start()
                .child(div().min_w_0().truncate().child(text(label)))
        };
        control
            .when(primary, |s| s.bg(self.primary))
            .active(move |s| s.bg(if primary {
                self.sidebar.blend(self.primary.opacity(0.78))
            } else {
                self.sidebar.blend(self.primary.opacity(0.14))
            }))
            .focus_visible(move |s| s.shadow(vec![
                BoxShadow::new(px(0.), px(0.), self.primary.opacity(0.45)).spread_radius(px(2.)),
            ]))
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
            .tooltip(move|w,cx|Tooltip::new(label).build(w,cx))
            .flex()
            .items_center()
            .justify_start()
            .w_full()
            .min_w_0()
            .h(px(32.))
            .px(px(ACTION_PADDING - PROJECT_BORDER))
            .py(px(4.))
            .gap(px(ACTION_GAP))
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
            .active(move |s| s.bg(self.muted).border_color(self.primary.opacity(0.4)))
            .focus_visible(move |s| s.border_color(self.primary).bg(self.muted))
            .hover(move |s| s.bg(self.muted))
    }
}

impl crate::workspace::Workspace {
    pub(super) fn section_row(
        &self,
        section: crate::sidebar_tree::Section,
        heading: Button,
        cx: &Context<Self>,
    ) -> AnyElement {
        use crate::sidebar_tree::Section;
        let (label, svg) = match section {
            Section::Bots => return self.bot_heading(heading, cx),
            Section::Pinned => return heading.into_any_element(),
            Section::Chats => ("新建聊天", crate::chrome::PEN),
            Section::Projects => ("打开文件夹", include_bytes!("../assets/sidebar/FolderOpenDot.svg").as_slice()),
        };
        let c = crate::appearance::Colors::get(cx);
        let action = c.button(label, label, icon(svg, TREE_ICON))
            .size_6()
            .justify_end()
            .rounded_md()
            .opacity(0.)
            .disabled(self.busy || self.pending || (section == Section::Projects && self.api.is_none()))
            .group_hover("section-row", |s| s.opacity(1.))
            .focus_visible(move |s| s.opacity(1.).text_color(c.primary_text()))
            .on_click(cx.listener(move |s, _, w, cx| {
                cx.stop_propagation();
                if section == Section::Chats {
                    s.begin_chat_in(None, w, cx);
                } else {
                    s.choose_folder(w, cx);
                }
            }));
        gpui_kit::component::h_flex()
            .group("section-row")
            .w_full().h(px(32.)).pr(px(6.))
            .child(heading.flex_1().min_w_0())
            .child(action)
            .into_any_element()
    }
}
