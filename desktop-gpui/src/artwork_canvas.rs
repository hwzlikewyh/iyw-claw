use super::*;
use std::{cell::Cell, rc::Rc};

const TILE: u32 = 256;
const CELL: u32 = 8;
const SHADE: u8 = 17;
const SCROLL_LINE: f32 = 20.;

#[derive(Default)]
pub(super) struct Viewport {
    pan: Rc<Cell<Point<Pixels>>>,
    drag: Option<Point<Pixels>>,
    grid: Option<(bool, Arc<RenderImage>)>,
}

impl Viewport {
    pub(super) fn release(&mut self, cx: &mut App) {
        if let Some((_, image)) = self.grid.take() {
            cx.drop_image(image, None);
        }
    }

    pub(super) fn reset(&mut self) {
        self.pan.set(Point::default());
        self.drag = None;
    }

    pub(super) fn prepare(&mut self, cx: &mut App) {
        let dark = Colors::get(cx).dark;
        if self.grid.as_ref().is_some_and(|(mode, _)| *mode == dark) {
            return;
        }
        self.release(cx);
        let shade = if dark { 255 } else { 0 };
        let pixels = image::RgbaImage::from_fn(TILE, TILE, |x, y| {
            let alpha = if (x / CELL + y / CELL) % 2 == 0 { SHADE } else { 0 };
            image::Rgba([shade, shade, shade, alpha])
        });
        self.grid = Some((dark, Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))));
    }

    fn move_pointer(&mut self, event: &MouseMoveEvent) -> bool {
        let Some(last) = self.drag else { return false };
        if event.pressed_button != Some(MouseButton::Right) {
            self.drag = None;
            return false;
        }
        self.drag = Some(event.position);
        self.pan.set(self.pan.get() + event.position - last);
        true
    }
}

impl Stack {
    fn paint_layers(&self, images: Vec<Arc<RenderImage>>) -> impl IntoElement + use<> {
        let zoom = self.zoom;
        let pan = self.viewport.pan.clone();
        let grid = self.viewport.grid.as_ref().map(|(_, grid)| grid.clone());
        canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                let region = fit(bounds, &images[0], (zoom, &pan));
                if let Some(grid) = grid {
                    draw_grid(grid, bounds.intersect(&region), w);
                }
                for image in images {
                    let _ = w.paint_image(bounds, region, Corners::all(px(0.)), image, 0, false);
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }
    pub(super) fn stage(&self, images: Vec<Arc<RenderImage>>, cx: &Context<Self>) -> AnyElement {
        let colors = Colors::get(cx);
        let panel = div().flex_1().min_w_0().min_h_0().relative().overflow_hidden().bg(colors.muted.opacity(0.3));
        if images.is_empty() {
            let hint = if self.loading.is_some() {
                "正在加载…"
            } else if self.layers.iter().all(|l| l.failed) {
                "图层加载失败"
            } else {
                "所有图层已隐藏"
            };
            return panel
                .flex()
                .justify_center()
                .items_center()
                .text_color(colors.muted_fg)
                .child(hint)
                .into_any_element();
        }
        let paint = self.paint_layers(images);
        panel
            .id("stack-canvas")
            .role(Role::Canvas)
            .aria_label("设计预览画布")
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|s, e: &MouseDownEvent, _, cx| {
                    s.viewport.drag = Some(e.position);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                if s.viewport.move_pointer(e) {
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Right, cx.listener(|s, _, _, _| s.viewport.drag = None))
            .on_mouse_up_out(MouseButton::Right, cx.listener(|s, _, _, _| s.viewport.drag = None))
            .on_scroll(cx.listener(|s, e: &ScrollEvent, _, cx| {
                if s.zoom > 1. {
                    s.viewport.pan.set(s.viewport.pan.get() + e.delta.pixel_delta(px(SCROLL_LINE)));
                    cx.notify();
                }
                cx.stop_propagation();
            }))
            .child(paint)
            .into_any_element()
    }
}

// 直接根据布局完成后的可用区域计算所有图层共用的画布，避免滚动容器内的百分比高度塌缩。
fn fit(bounds: Bounds<Pixels>, image: &RenderImage, (zoom, pan): (f32, &Cell<Point<Pixels>>)) -> Bounds<Pixels> {
    let original = image.size(0);
    let scale = (f32::from(bounds.size.width) / original.width.0 as f32)
        .min(f32::from(bounds.size.height) / original.height.0 as f32)
        * zoom;
    let dims = size(px(original.width.0 as f32 * scale), px(original.height.0 as f32 * scale));
    let offset = point((bounds.size.width - dims.width) / 2., (bounds.size.height - dims.height) / 2.);
    let limit = offset.map(|v| (-v).max(px(0.)));
    let pos = point(pan.get().x.clamp(-limit.x, limit.x), pan.get().y.clamp(-limit.y, limit.y));
    pan.set(pos);
    Bounds::new(bounds.origin + offset + pos, dims)
}

fn draw_grid(grid: Arc<RenderImage>, visible: Bounds<Pixels>, w: &mut Window) {
    let edge = px(TILE as f32);
    let mut y = visible.origin.y;
    while y < visible.bottom() {
        let mut x = visible.origin.x;
        while x < visible.right() {
            let rect = Bounds::new(point(x, y), size(edge, edge));
            let _ = w.paint_image(visible, rect, Corners::all(px(0.)), grid.clone(), 0, false);
            x += edge;
        }
        y += edge;
    }
}
