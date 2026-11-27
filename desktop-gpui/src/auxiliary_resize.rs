use crate::workspace::Workspace;
use gpui_kit::{
    base::{resize_handle, HandleEdge},
    *,
};

const DEFAULT_WIDTH: f32 = 320.;
const MIN_WIDTH: f32 = 200.;
const MAX_WIDTH: f32 = 900.;

#[derive(Clone)]
struct Drag;
impl Render for Drag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Workspace {
    fn max_aux_width(&self, w: &Window) -> f32 {
        let left = if self.home.collapsed {
            crate::sidebar::RAIL_WIDTH
        } else {
            self.home.shown_width(w)
        };
        (f32::from(w.viewport_size().width) - left - MIN_WIDTH).clamp(MIN_WIDTH, MAX_WIDTH)
    }
    pub(crate) fn aux_width(&self, w: &Window) -> f32 {
        self.home
            .auxiliary_width
            .unwrap_or(DEFAULT_WIDTH)
            .clamp(MIN_WIDTH, self.max_aux_width(w))
    }
    pub(crate) fn aux_edge(&self, cx: &Context<Self>) -> impl IntoElement {
        resize_handle("auxiliary-edge", Axis::Horizontal)
            .inside(HandleEdge::Trailing)
            .role(Role::Splitter)
            .aria_label("调整辅助面板宽度")
            .tab_stop(true)
            .on_drag(Drag, |d, _, _, cx| cx.new(|_| d.clone()))
            .on_drag_move(cx.listener(|s, e: &DragMoveEvent<Drag>, w, cx| {
                s.home.auxiliary_width = Some(
                    (f32::from(w.viewport_size().width - e.event.position.x))
                        .clamp(MIN_WIDTH, s.max_aux_width(w)),
                );
                cx.notify();
            }))
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                let limit = s.max_aux_width(w);
                let step = if e.keystroke.modifiers.shift {
                    limit
                } else {
                    f32::from(w.viewport_size().width) * 0.1
                };
                let width = match e.keystroke.key.as_str() {
                    "left" => s.aux_width(w) + step,
                    "right" => s.aux_width(w) - step,
                    "home" => MIN_WIDTH,
                    "end" => limit,
                    _ => return,
                };
                s.home.auxiliary_width = Some(width.clamp(MIN_WIDTH, limit));
                w.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }))
    }
}
