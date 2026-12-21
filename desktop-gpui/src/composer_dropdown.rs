use gpui_kit::{
    assets::IconName,
    base::{Button, Scrollbar, ScrollbarMode},
    component::{button::ButtonCustomVariant, popover::PopoverState, v_flex, ActiveTheme, Icon},
    prelude::FluentBuilder,
    *,
};
use std::time::Duration;

const RADIUS: f32 = 1.125;
const INSET: f32 = 0.25;
const OPEN_TIME: Duration = Duration::from_millis(100);

pub(crate) fn trigger_style(cx: &App) -> ButtonCustomVariant {
    let theme = cx.theme();
    ButtonCustomVariant::new(cx)
        .foreground(secondary(cx))
        .hover(theme.accent)
        .active(theme.foreground.opacity(0.08))
}

pub(crate) fn secondary(cx: &App) -> Hsla {
    let theme = cx.theme();
    theme.muted_foreground.blend(theme.popover_foreground.opacity(0.18))
}

pub(crate) fn accent(cx: &App) -> Hsla {
    let theme = cx.theme();
    theme.primary.blend(theme.popover_foreground.opacity(0.33))
}

pub(crate) fn radio(row: Button, checked: bool, cx: &App) -> Button {
    let tint = cx.theme().primary;
    row.role(Role::MenuItemRadio)
        .aria_toggled(checked.into())
        .when(checked, |r| r.bg(tint.opacity(0.09)).hover(move |v| v.bg(tint.opacity(0.14))))
        .child(
            div()
                .size_4()
                .flex_shrink_0()
                .when(checked, |v| v.child(Icon::from(IconName::Check).size_4().text_color(accent(cx)))),
        )
}

#[derive(Default)]
pub(crate) struct Menu {
    rows: Vec<AnyElement>,
    targets: Vec<(usize, FocusHandle)>,
    initial: Option<usize>,
}

impl Menu {
    pub fn initial_selection(&mut self, current: Option<usize>) {
        self.initial = current;
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn row(
        &self,
        label: impl Into<SharedString>,
        cx: &Context<PopoverState>,
        activate: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Button {
        let popup = cx.weak_entity();
        let hover = cx.theme().accent;
        let pressed = cx.theme().popover_foreground.opacity(0.1);
        let ring = accent(cx).opacity(0.75);
        Button::new(("menu-item", self.rows.len()))
            .role(Role::MenuItem)
            .accessibility_label(label)
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .justify_start()
            .min_h(rems(2.25))
            .border_1()
            .border_color(transparent_black())
            .px(rems(0.6875))
            .py(rems(0.4375))
            .gap(rems(0.625))
            .text_sm()
            .line_height(rems(1.25))
            .rounded(rems(RADIUS - INSET))
            .hover(move |v| v.bg(hover))
            .active(move |v| v.bg(pressed))
            .focus_visible(move |v| v.bg(hover).border_color(ring))
            .on_click(move |_, w, cx| {
                if popup.update(cx, |p, cx| p.dismiss(w, cx)).is_ok() {
                    activate(w, cx);
                }
            })
    }

    pub fn push(&mut self, mut row: Button, w: &mut Window, cx: &mut App) {
        let ix = self.rows.len();
        if row.is_disabled() {
            row = row.opacity(0.55);
        } else {
            let handle = w.use_keyed_state(("menu-focus", ix), cx, |_, cx| cx.focus_handle());
            let focus = handle.read(cx).clone();
            row = row.track_focus(&focus);
            self.targets.push((ix, focus));
        }
        self.rows.push(row.into_any_element());
    }

    pub fn heading(&mut self, label: &'static str, cx: &App) {
        let heading = div()
            .flex_shrink_0()
            .px_3()
            .pt_2()
            .pb_1()
            .text_xs()
            .line_height(rems(1.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(secondary(cx))
            .child(label);
        self.rows.push(heading.into_any_element());
    }

    pub fn separator(&mut self, cx: &App) {
        let rule = div().flex_shrink_0().h(px(1.)).mx_3().my_1().bg(cx.theme().border.opacity(0.62));
        self.rows.push(rule.into_any_element());
    }

    pub fn render(
        self,
        (label, width, max_height): (impl Into<SharedString>, f32, f32),
        w: &mut Window,
        cx: &mut Context<PopoverState>,
    ) -> AnyElement {
        let viewport = w.viewport_size();
        let width = (w.rem_size() * width).min(viewport.width - px(16.));
        self.render_in((label, width, viewport.height * max_height), w, cx)
    }

    pub fn render_in(
        self,
        (label, width, height): (impl Into<SharedString>, Pixels, Pixels),
        w: &mut Window,
        cx: &mut Context<PopoverState>,
    ) -> AnyElement {
        let (focus, scroll) = navigation(self.initial, w, cx);
        let thumb = Scrollbar::vertical(&scroll).mode(ScrollbarMode::Hover);
        let start = self.initial.and_then(|i| self.targets.iter().position(|(ix, _)| *ix == i));
        let targets = self.targets;
        let popup = cx.weak_entity();
        let theme = cx.theme();
        let list = v_flex()
            .id("dropdown-items")
            .role(Role::Menu)
            .aria_label(label)
            .track_focus(&focus)
            .max_h(height)
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .children(self.rows)
            .on_key_down(move |event, w, cx| {
                let key = event.keystroke.key.as_str();
                if key == "tab" {
                    let _ = popup.update(cx, |p, cx| p.dismiss(w, cx));
                    return;
                }
                let current = targets.iter().position(|(_, focus)| focus.is_focused(w)).or(start);
                if let Some(next) = destination(key, current, targets.len()) {
                    let (index, focus) = &targets[next];
                    scroll.scroll_to_item(*index);
                    focus.focus(w, cx);
                    cx.stop_propagation();
                }
            });
        let panel = surface(cx)
            .w(width)
            .text_color(theme.popover_foreground)
            .child(div().relative().child(list).child(thumb));
        if cx.reduce_motion() || !w.is_visible() {
            return panel.into_any_element();
        }
        panel
            .with_animation("dropdown-open", Animation::new(OPEN_TIME), |v, t| {
                v.opacity(1. - (1. - t).powi(3))
            })
            .into_any_element()
    }
}

fn navigation(
    initial: Option<usize>,
    w: &mut Window,
    cx: &mut Context<PopoverState>,
) -> (FocusHandle, ScrollHandle) {
    let popup = cx.weak_entity();
    let nav = w.use_keyed_state("menu-keyboard", cx, |w, cx| {
        let handle = cx.focus_handle();
        let focus = handle.clone();
        // 首帧完成后把按键交给列表，避免抢走刚切换的窗口或输入框焦点。
        w.defer(cx, move |w, cx| {
            if let Some(menu) = popup.upgrade() {
                let state = menu.read(cx);
                if state.is_open() && state.focus_handle(cx).is_focused(w) {
                    focus.focus(w, cx);
                }
            }
        });
        let scroll = ScrollHandle::new();
        if let Some(ix) = initial {
            scroll.scroll_to_item(ix);
        }
        (handle, scroll)
    });
    nav.read(cx).clone()
}

pub(crate) fn surface(cx: &App) -> Div {
    v_flex()
        .p(rems(INSET))
        .font(crate::dialog_controls::font())
        .rounded(rems(RADIUS))
        .bg(cx.theme().popover)
        .shadow(vec![
            BoxShadow::new(px(0.), px(8.), black().opacity(0.13)).blur_radius(px(24.)).spread_radius(px(-4.)),
            BoxShadow::new(px(0.), px(2.), black().opacity(0.06)).blur_radius(px(6.)),
            BoxShadow::new(px(0.), px(0.), cx.theme().foreground.opacity(0.07)).spread_radius(px(1.)),
        ])
}

fn destination(key: &str, current: Option<usize>, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    match key {
        "up" => Some(current.map_or(last, |i| (i + last) % count)),
        "down" => Some(current.map_or(0, |i| (i + 1) % count)),
        "home" => Some(0),
        "end" => Some(last),
        _ => None,
    }
}
