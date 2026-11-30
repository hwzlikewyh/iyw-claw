use crate::{appearance::Colors, composer_source_menu::Scope, composer_task::Mode, workspace::Workspace};
use gpui_kit::{
    assets::IconName,
    base::{Button, Popover},
    component::{h_flex, v_flex, ActiveTheme, Icon},
    *,
};
use std::time::Duration;

impl Workspace {
    pub(crate) fn task_rail(&self, w: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let (mode, sent) = self.shown_task(cx)?;
        let dark = Colors::get(cx).dark;
        let sky: Hsla = rgb(0x0ea5e9).into();
        let text: Hsla = rgb(if dark { 0x7dd3fc } else { 0x075985 }).into();
        let accent = if dark { rgb(0x7dd3fc) } else { rgb(0x0369a1) };
        let remove = format!("移除{}指令标记", mode.label());
        let pulse = sent && w.is_visible() && !cx.reduce_motion();
        Some(
            h_flex()
                .mx_2()
                .mt_2()
                .h(rems(2.))
                .flex_shrink_0()
                .min_w_0()
                .gap_1()
                .px(rems(0.375))
                .rounded(px(4.))
                .border_1()
                .border_color(sky.opacity(0.25))
                .bg(sky.opacity(0.07))
                .text_color(text)
                .child(self.task_replacer(mode, cx))
                .child(
                    h_flex()
                        .id("task-mode-status")
                        .role(Role::Status)
                        .aria_label(if sent { "指令已发送" } else { "待发送" })
                        .px_1()
                        .gap(rems(0.375))
                        .text_size(rems(0.6875))
                        .text_color(accent)
                        .flex_shrink_0()
                        .child(status_dot(sky, sent, pulse))
                        .child(if sent { "指令已发送" } else { "待发送" }),
                )
                .child(
                    Button::new("remove-task-mode")
                        .size(rems(1.5))
                        .flex_shrink_0()
                        .rounded(px(3.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .accessibility_label(remove.clone())
                        .hover(move |b| b.bg(sky.opacity(0.1)))
                        .child(Icon::from(IconName::X).size(rems(0.875)))
                        .tooltip(move |w, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(remove.clone()).build(w, cx)
                        })
                        .on_click(cx.listener(|s, _, w, cx| s.remove_task(w, cx))),
                )
                .into_any_element(),
        )
    }

    fn task_replacer(&self, mode: Mode, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let scope = Scope::of(self);
        let options = self.task_choices();
        let accent: Hsla = rgb(0x0ea5e9).into();
        let label = format!("替换{}", mode.label());
        let trigger = Button::new("task-mode-trigger")
            .accessibility_label(label.clone())
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .justify_start()
            .gap_2()
            .rounded(px(3.))
            .px(rems(0.375))
            .py_1()
            .hover(move |b| b.bg(accent.opacity(0.1)))
            .child(Icon::from(mode.icon()).size(rems(0.875)).flex_shrink_0())
            .child(div().truncate().text_xs().font_weight(FontWeight::MEDIUM).child(mode.label()))
            .child(Icon::from(IconName::ChevronDown).size(rems(0.75)).flex_shrink_0());
        Popover::new("task-mode-picker")
            .flex_1()
            .min_w_0()
            .anchor(Anchor::BottomLeft)
            .offset(px(4.))
            .trigger(trigger)
            .content(move |_, w, cx| {
                let mut panel = v_flex()
                    .id("replace-task-options")
                    .role(Role::Menu)
                    .aria_label(label)
                    .w(rems(18.))
                    .max_w(w.viewport_size().width - px(16.))
                    .p_1()
                    .rounded(rems(1.125))
                    .bg(cx.theme().popover)
                    .text_color(cx.theme().popover_foreground)
                    .shadow_lg();
                for (mode, command) in options {
                    let (owner, scope, popup) = (owner.clone(), scope.clone(), cx.weak_entity());
                    panel = panel.child(option(mode, cx).on_click(move |_, w, cx| {
                        let _ = popup.update(cx, |p, cx| p.dismiss(w, cx));
                        let _ = owner.update(cx, |s, cx| {
                            if Scope::of(s) == scope
                                && s.task_choices().iter().any(|(m, c)| *m == mode && *c == command)
                            {
                                if let Err(e) = s.select_composer_task(&command, w, cx) {
                                    s.status = e;
                                }
                                cx.notify();
                            }
                        });
                    }));
                }
                panel
            })
    }
}

fn option(mode: Mode, cx: &App) -> Button {
    let accent = cx.theme().accent;
    Button::new(mode.id())
        .role(Role::MenuItem)
        .accessibility_label(mode.label())
        .w_full()
        .flex()
        .items_center()
        .justify_start()
        .text_left()
        .gap(rems(0.625))
        .px_3()
        .py_2()
        .rounded(rems(0.875))
        .hover(move |b| b.bg(accent))
        .focus_visible(move |b| b.bg(accent))
        .child(Icon::from(mode.icon()).size(rems(1.)).flex_shrink_0())
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(rems(0.125))
                .pr_2()
                .child(div().text_sm().line_height(rems(1.25)).child(mode.label()))
                .child(
                    div()
                        .text_xs()
                        .line_height(rems(1.03125))
                        .text_color(cx.theme().muted_foreground)
                        .child(mode.detail()),
                ),
        )
}

fn status_dot(sky: Hsla, sent: bool, pulse: bool) -> AnyElement {
    let dot = div().size(rems(0.375)).rounded_full().bg(sky.opacity(if sent { 1. } else { 0.7 }));
    if pulse {
        dot.with_animation(
            "sent-task-pulse",
            Animation::new(Duration::from_secs(2)).repeat(),
            |dot, progress| dot.opacity(0.75 + 0.25 * (progress * std::f32::consts::TAU).cos()),
        )
        .into_any_element()
    } else {
        dot.into_any_element()
    }
}
