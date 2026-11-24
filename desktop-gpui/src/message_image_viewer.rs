use super::{tile::PictureHost, LoadedPicture};
use crate::{motion::DialogLayout, native_dialog::NativeDialog};
use gpui_kit::{
    component::{h_flex, v_flex},
    prelude::FluentBuilder,
    *,
};
use std::{rc::Rc, sync::Arc};

#[path = "message_image_viewer_controls.rs"]
mod controls;

const FIT_PADDING: f32 = 96.;
const MAX_FIT_SCALE: f32 = 2.;
const ZOOM_MIN: f32 = 0.5;
const ZOOM_MAX: f32 = 3.;
const ZOOM_STEP: f32 = 0.25;

struct ImageViewer {
    picture: LoadedPicture,
    displayed: Arc<RenderImage>,
    title: String,
    modal: Option<WeakEntity<NativeDialog>>,
    zoom: f32,
    rotation: i32,
    pan: Point<Pixels>,
    dragging: Option<Point<Pixels>>,
    error: Option<String>,
    rotating: Option<Task<()>>,
    saving: bool,
}

pub(super) fn open(
    host: &PictureHost,
    picture: (String, LoadedPicture),
    w: &mut Window,
    cx: &mut App,
) {
    let (title, picture) = picture;
    let viewer = cx.new(|cx| {
        cx.on_release(|viewer: &mut ImageViewer, cx| {
            cx.drop_image(viewer.displayed.clone(), None);
            cx.drop_image(viewer.picture.render.clone(), None);
        })
        .detach();
        ImageViewer {
            displayed: picture.render.clone(),
            picture,
            title,
            modal: None,
            zoom: 1.,
            rotation: 0,
            pan: point(px(0.), px(0.)),
            dragging: None,
            error: None,
            rotating: None,
            saving: false,
        }
    });
    let content = viewer.clone();
    let result = host.workspace.update(cx, |workspace, cx| {
        workspace.open_native_dialog(
            (
                DialogLayout::Image,
                "图片预览",
                Rc::new(move |_, _| content.clone().into_any_element()),
                Rc::new(|_| true),
            ),
            w,
            cx,
        )
    });
    if let Ok(dialog) = result {
        viewer.update(cx, |v, _| v.modal = Some(dialog.downgrade()));
    }
}

impl ImageViewer {
    fn zoom_to(&mut self, value: f32, cx: &mut Context<Self>) {
        self.zoom = value.clamp(ZOOM_MIN, ZOOM_MAX);
        self.pan = point(px(0.), px(0.));
        cx.notify();
    }

    fn close(&self, w: &mut Window, cx: &mut App) {
        if let Some(modal) = &self.modal {
            NativeDialog::dismiss(modal, w, cx);
        }
    }

    fn rotate(&mut self, delta: i32, cx: &mut Context<Self>) {
        if self.rotating.is_some() || self.saving {
            return;
        }
        let rotation = (self.rotation + delta).rem_euclid(360);
        let original = self.picture.render.clone();
        self.rotating = Some(cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { super::save::rotate(original, rotation) })
                .await;
            let _ = view.update(cx, |v, cx| {
                match result {
                    Ok(image) => {
                        cx.drop_image(v.displayed.clone(), None);
                        v.displayed = image;
                        v.rotation = rotation;
                        v.pan = point(px(0.), px(0.));
                    }
                    Err(error) => v.error = Some(error),
                }
                v.rotating = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn download(&mut self, cx: &mut Context<Self>) {
        if self.saving || self.rotating.is_some() {
            return;
        }
        self.saving = true;
        self.error = None;
        let view = cx.weak_entity();
        super::save::save(
            (self.picture.clone(), self.title.clone(), self.rotation),
            move |error, cx| {
                let _ = view.update(cx, |v, cx| {
                    v.saving = false;
                    v.error = error;
                    cx.notify();
                });
            },
            cx,
        );
        cx.notify();
    }

    fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(previous) = self.dragging else {
            return;
        };
        if event.pressed_button == Some(MouseButton::Left) {
            self.pan = self.pan + event.position - previous;
            self.dragging = Some(event.position);
        } else {
            self.dragging = None;
        }
        cx.notify();
    }

    fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(20.));
        if event.modifiers.control || event.modifiers.platform {
            let direction = if delta.y > px(0.) { 1. } else { -1. };
            self.zoom_to(self.zoom + direction * ZOOM_STEP, cx);
        } else {
            self.pan = self.pan + delta;
            cx.notify();
        }
        cx.stop_propagation();
    }

    fn stage(&mut self, available: Size<Pixels>, cx: &mut Context<Self>) -> impl IntoElement {
        let dimensions = self.displayed.size(0);
        let original = size(dimensions.width.0 as f32, dimensions.height.0 as f32);
        let fit = ((f32::from(available.width) - FIT_PADDING).max(1.) / original.width)
            .min((f32::from(available.height) - FIT_PADDING).max(1.) / original.height)
            .min(MAX_FIT_SCALE);
        let width = px(original.width * fit * self.zoom);
        let height = px(original.height * fit * self.zoom);
        let limit = point(
            ((width - available.width) / 2.).max(px(0.)),
            ((height - available.height) / 2.).max(px(0.)),
        );
        self.pan.x = self.pan.x.clamp(-limit.x, limit.x);
        self.pan.y = self.pan.y.clamp(-limit.y, limit.y);
        div()
            .id("image-workspace")
            .relative()
            .w_full()
            .h(available.height)
            .overflow_hidden()
            .cursor(if self.dragging.is_some() {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::OpenHand
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, e: &MouseDownEvent, _, cx| {
                    v.dragging = Some(e.position);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|v, e: &MouseMoveEvent, _, cx| v.drag(e, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.dragging = None;
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| v.scroll(e, cx)))
            .child(
                img(self.displayed.clone())
                    .absolute()
                    .w(width)
                    .h(height)
                    .left((available.width - width) / 2. + self.pan.x)
                    .top((available.height - height) / 2. + self.pan.y),
            )
    }
}

impl Render for ImageViewer {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = DialogLayout::Image.width(f32::from(w.viewport_size().width));
        let height = (f32::from(w.viewport_size().height) * 0.88).min(820.);
        let stage = self.stage(size(px(width), px((height - 112.).max(1.))), cx);
        v_flex()
            .id("image-viewer")
            .relative()
            .h(px(height))
            .min_w_0()
            .overflow_hidden()
            .rounded(px(crate::message_image::CARD_RADIUS))
            .bg(Hsla::from(rgb(0x09090b)).opacity(0.96))
            .text_color(white())
            .on_key_down(cx.listener(
                |v, e: &KeyDownEvent, _, cx| match e.keystroke.key.as_str() {
                    "+" | "=" => v.zoom_to(v.zoom + ZOOM_STEP, cx),
                    "-" => v.zoom_to(v.zoom - ZOOM_STEP, cx),
                    "0" => v.zoom_to(1., cx),
                    _ => {}
                },
            ))
            .child(self.header(cx))
            .child(stage)
            .child(self.footer(cx))
            .when_some(self.error.clone(), |s, error| {
                s.child(
                    div()
                        .absolute()
                        .bottom(px(60.))
                        .left_3()
                        .right_3()
                        .p_2()
                        .rounded(px(crate::message_image::CARD_RADIUS))
                        .bg(rgb(0x7f1d1d))
                        .text_sm()
                        .child(error),
                )
            })
    }
}
