use super::*;
use gpui_kit::component::ActiveTheme;
use std::time::{Duration, Instant};

const HOVER_DELAY: Duration = Duration::from_millis(120);
const SKIP_DELAY: Duration = Duration::from_millis(100);
#[derive(Default)]
pub(super) struct Hover {
    pub(super) row: Option<usize>,
    bounds: Bounds<Pixels>,
    visible: bool,
    task: Option<Task<()>>,
    left: Option<Instant>,
}

impl Workspace {
    pub(super) fn marker_hover(
        &mut self,
        index: usize,
        anchor: Bounds<Pixels>,
        over: bool,
        cx: &mut Context<Self>,
    ) {
        let hover = &mut self.history.navigation.hover;
        if !over && hover.row != Some(index) {
            return;
        }
        hover.task.take();
        if !over {
            if hover.visible {
                hover.left = Some(Instant::now());
            }
            hover.visible = false;
            hover.row = None;
        } else {
            hover.bounds = anchor;
            hover.row = Some(index);
            hover.visible =
                hover.visible || hover.left.is_some_and(|last| last.elapsed() < SKIP_DELAY);
            if !hover.visible {
                hover.task = Some(cx.spawn(async move |view, cx| {
                    cx.background_executor().timer(HOVER_DELAY).await;
                    let _ = view.update(cx, |s, cx| {
                        let hover = &mut s.history.navigation.hover;
                        if hover.row == Some(index) {
                            hover.visible = true;
                            cx.notify();
                        }
                    });
                }));
            }
        }
        cx.notify();
    }
    pub(super) fn marker_events(
        &self,
        button: Button,
        (index, marker): (usize, Entity<super::motion::Marker>),
        cx: &Context<Self>,
    ) -> Button {
        use gpui_kit::base::ElementExt;
        let measure = marker.clone();
        button
            .on_prepaint(move |bounds, _, cx| measure.read(cx).bounds.set(bounds))
            .on_hover(cx.listener(move |s, over: &bool, _, cx| {
                s.marker_hover(index, marker.read(cx).bounds.get(), *over, cx)
            }))
    }
    pub(super) fn nav_card(&self, w: &Window, cx: &App) -> Option<impl IntoElement> {
        let nav = &self.history.navigation;
        let hover = &nav.hover;
        let entry = nav.entries.get(hover.row?)?;
        if !hover.visible || self.dialog_count > 0 {
            return None;
        }
        let c = Colors::get(cx);
        let card_width = (w.rem_size() * 20.).min(w.viewport_size().width - px(24.));
        let content_width = card_width - w.rem_size() * 1.5 - px(2.);
        let mut card = v_flex()
            .id("message-nav-preview")
            .role(Role::Tooltip)
            .w(card_width)
            .p_3()
            .rounded(rems(0.625))
            .border_1()
            .border_color(c.border)
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .shadow_md()
            .text_sm()
            .line_height(rems(1.25))
            .child(
                div()
                    .line_clamp(2)
                    .font_weight(FontWeight::MEDIUM)
                    .max_h(rems(2.5))
                    .overflow_hidden()
                    .child(super::text::excerpt(
                        &entry.label,
                        (content_width, 2, FontWeight::MEDIUM),
                        w,
                        cx,
                    )),
            );
        if !entry.preview.is_empty() {
            card = card.child(
                div()
                    .mt_2()
                    .line_clamp(3)
                    .text_color(c.muted_fg)
                    .max_h(rems(3.75))
                    .overflow_hidden()
                    .child(super::text::excerpt(
                        &entry.preview,
                        (content_width, 3, FontWeight::NORMAL),
                        w,
                        cx,
                    )),
            );
        }
        Some(
            deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .attach(hover.bounds, Anchor::TopRight)
                    .offset(point(px(4.), px(-4.)))
                    .snap_to_window_with_margin(px(12.))
                    .child(card),
            )
            .with_priority(1),
        )
    }
}
