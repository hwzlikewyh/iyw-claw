use super::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};

#[path = "image_edit_actions.rs"]
mod actions;
#[path = "image_edit_export.rs"]
pub(super) mod export;
#[path = "image_edit_gestures.rs"]
mod gestures;
#[path = "image_edit_hit.rs"]
mod hit;
#[path = "image_edit_model.rs"]
pub(super) mod model;
#[path = "image_edit_options.rs"]
mod options;
#[path = "image_edit_paint.rs"]
mod paint;
#[path = "image_edit_paths.rs"]
mod paths;
#[path = "image_edit_toolbar.rs"]
mod toolbar;

use model::Tool;
use paint::Viewport;

pub(super) enum Gesture {
    Draw(Point<f32>),
    Move {
        at: Point<f32>,
        before: model::Snapshot,
        handle: Option<usize>,
    },
}

pub(super) struct TextEntry {
    pub at: Point<f32>,
    pub input: Entity<InputState>,
    _events: Subscription,
}

impl ImageViewer {
    pub(crate) fn toggle_editor(&mut self, active: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.finish_text(w, cx);
        self.editor.active = active;
        self.editor.choose(Tool::Select);
        self.gesture = None;
        self.style_menu = None;
        self.pan = point(px(0.), px(0.));
        if !active && self.editor.modified() {
            self.render_edited(cx);
        } else if !active {
            self.rotate(0, cx);
        }
        cx.notify();
    }

    pub(crate) fn edit_stage(
        &mut self,
        available: Size<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let stage = self.editor.size;
        let fit = ((f32::from(available.width) - FIT_PADDING).max(1.) / stage.width)
            .min((f32::from(available.height) - FIT_PADDING).max(1.) / stage.height)
            .min(MAX_FIT_SCALE);
        let scale = fit * self.zoom;
        let image_size = stage.map(|v| px(v * scale));
        let image_origin = point(
            (available.width - image_size.width) / 2.,
            (available.height - image_size.height) / 2.,
        );
        let content = self.edit_canvas((image_origin, image_size, scale));
        let mut surface = div()
            .id("image-edit-canvas")
            .role(Role::Canvas)
            .aria_label("图片编辑画布")
            .relative()
            .w_full()
            .h(available.height)
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                    v.edit_down((e.position, scale, image_origin), w, cx)
                }),
            )
            .on_mouse_move(cx.listener(move |v, e: &MouseMoveEvent, _, cx| {
                v.edit_move((e, scale, image_origin), cx)
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|v, _, _, cx| v.edit_up(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|v, _, _, cx| v.edit_up(cx)))
            .on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| v.scroll(e, cx)))
            .child(content);
        surface = self.text_overlay(surface, (available, image_origin, scale));
        let _ = w;
        surface.into_any_element()
    }

    fn text_overlay(
        &self,
        mut surface: Stateful<Div>,
        (available, image_origin, scale): (Size<Pixels>, Point<Pixels>, f32),
    ) -> Stateful<Div> {
        if let Some(entry) = &self.text_entry {
            let at = entry.at.map(|v| px(v * scale)) + image_origin;
            surface = surface.child(
                div()
                    .absolute()
                    .left(at.x)
                    .top(at.y)
                    .w((available.width - at.x - px(12.))
                        .min(px(320.))
                        .max(px(80.)))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(Input::new(&entry.input)),
            );
        }
        surface
    }

    fn edit_canvas(
        &self,
        (image_origin, image_size, scale): (Point<Pixels>, Size<Pixels>, f32),
    ) -> impl IntoElement {
        let tracker = self.edit_bounds.clone();
        let drawing = paint::Drawing::from(&self.editor);
        let picture = self.picture.render.clone();
        canvas(
            move |bounds, _, _| {
                tracker.set(bounds);
                bounds
            },
            move |_, bounds, w, cx| {
                let area = Viewport {
                    bounds: Bounds::new(bounds.origin + image_origin, image_size),
                    scale,
                };
                let _ = w.paint_image(
                    area.bounds,
                    area.bounds,
                    Corners::all(px(0.)),
                    picture,
                    0,
                    false,
                );
                paint::paint(&drawing, &area, w, cx);
            },
        )
        .size_full()
    }

    fn start_text(&mut self, at: Point<f32>, w: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(w, cx).placeholder("输入标注文字"));
        input.update(cx, |input, cx| input.focus(w, cx));
        let events = cx.subscribe_in(&input, w, |v, _, event, w, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                v.finish_text(w, cx);
            }
        });
        self.text_entry = Some(TextEntry {
            at,
            input,
            _events: events,
        });
        cx.notify();
    }

    pub(crate) fn finish_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.text_entry.take() else {
            return;
        };
        let text = entry.input.read(cx).value().to_string();
        if text.trim().is_empty() {
            cx.notify();
            return;
        }
        let mut shape = self.editor.shape(entry.at);
        shape.tool = Tool::Text;
        shape.text = text.trim().into();
        let mut font = crate::dialog_controls::font();
        font.weight = FontWeight::BOLD;
        let run = TextRun {
            len: shape.text.len(),
            font,
            color: rgb(shape.color).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = w.text_system().shape_line(
            shape.text.clone().into(),
            px(model::TEXT_SIZE),
            &[run],
            None,
        );
        shape.bounds.size = size(f32::from(line.width) + 4., model::TEXT_SIZE * 1.2);
        self.editor.add(shape);
        w.focus(&self.focus, cx);
        cx.notify();
    }
}
