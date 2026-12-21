use super::{tile::PictureHost, LoadedPicture};
use crate::{motion::DialogLayout, native_dialog::NativeDialog};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};
use gpui_kit::{
    component::{h_flex, v_flex},
    prelude::FluentBuilder,
    *,
};
use std::cell::Cell;
use std::{rc::Rc, sync::Arc};

#[path = "message_image_viewer_actions.rs"]
mod actions;
#[path = "message_image_viewer_controls.rs"]
mod controls;
#[path = "image_edit.rs"]
mod edit;
#[path = "message_image_gallery.rs"]
mod gallery;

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
    gallery: gallery::Gallery,
    editor: edit::model::Editor,
    gesture: Option<edit::Gesture>,
    text_entry: Option<edit::TextEntry>,
    edit_bounds: Rc<Cell<Bounds<Pixels>>>,
    style_menu: Option<&'static str>,
    focus: FocusHandle,
}

pub(super) fn open(
    host: &PictureHost,
    picture: (Arc<super::Picture>, LoadedPicture),
    w: &mut Window,
    cx: &mut App,
) {
    open_mode(host, picture, (false,w,cx));
}

pub(super) fn open_mode(
    host: &PictureHost,
    picture: (Arc<super::Picture>, LoadedPicture),
    (edit,w,cx): (bool,&mut Window,&mut App),
) {
    let (source, picture) = picture;
    let gallery = gallery::Gallery::new(host, &source);
    let title = source.name.clone();
    let viewer = cx.new(|cx| ImageViewer::new((title, picture, gallery), cx));
    let content = viewer.clone();
    let guard = viewer.downgrade();
    let result = host.workspace.update(cx, |workspace, cx| {
        workspace.open_native_dialog(
            (
                DialogLayout::Image,
                "图片预览",
                Rc::new(move |_, _| content.clone().into_any_element()),
                Rc::new(move |cx| {
                    guard.upgrade().is_none_or(|v| {
                        let v = v.read(cx);
                        !v.saving && v.rotating.is_none()
                    })
                }),
            ),
            w,
            cx,
        )
    });
    if let Ok(dialog) = result {
        viewer.update(cx, |v, cx| {
            v.modal = Some(dialog.downgrade());
            if edit {
                v.toggle_editor(true,w,cx);
            }
            w.focus(&v.focus, cx);
        });
    }
}

impl ImageViewer {
    fn new(
        (title, picture, gallery): (String, LoadedPicture, gallery::Gallery),
        cx: &mut Context<Self>,
    ) -> Self {
        cx.on_release(|viewer: &mut ImageViewer, cx| {
            cx.drop_image(viewer.displayed.clone(), None);
            cx.drop_image(viewer.picture.render.clone(), None);
        })
        .detach();
        ImageViewer {
            displayed: picture.render.clone(),
            picture: picture.clone(),
            title,
            modal: None,
            zoom: 1.,
            rotation: 0,
            pan: point(px(0.), px(0.)),
            dragging: None,
            error: None,
            rotating: None,
            saving: false,
            gallery,
            editor: edit::model::Editor::new(
                picture.render.size(0).width.0 as f32,
                picture.render.size(0).height.0 as f32,
            ),
            gesture: None,
            text_entry: None,
            edit_bounds: Rc::new(Cell::new(Bounds::default())),
            style_menu: None,
            focus: cx.focus_handle(),
        }
    }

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
        if !self.editor.active && self.gallery_scroll(event, cx) {
            return;
        }
        if self.saving || self.rotating.is_some() {
            return;
        }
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
        let stage = self.gallery_stage(
            size(
                px(width),
                px((height - if self.editor.active { 116. } else { 112. }).max(1.)),
            ),
            w,
            cx,
        );
        let download = cx.weak_entity();
        let busy = self.saving || self.rotating.is_some() || !self.gallery.ready();
        v_flex()
            .id("image-viewer")
            .track_focus(&self.focus)
            .relative()
            .h(px(height))
            .min_w_0()
            .overflow_hidden()
            .rounded(px(crate::message_image::CARD_RADIUS))
            .bg(Hsla::from(rgb(0x09090b)).opacity(0.96))
            .text_color(white())
            .on_key_down(cx.listener(|v, e: &KeyDownEvent, w, cx| {
                if !v.edit_shortcuts(e, w, cx) {
                    v.shortcuts(e, w, cx);
                }
            }))
            .child(self.header(f32::from(w.viewport_size().width) >= 640., cx))
            .child(stage)
            .child(if self.editor.active {
                self.edit_footer(f32::from(w.viewport_size().width) >= 480., cx)
            } else {
                self.footer(cx)
            })
            .when_some(self.error.clone(), |s, error| {
                s.child(controls::error_notice(error))
            })
            .context_menu(move |menu, _, _| {
                let download = download.clone();
                menu.item(PopupMenuItem::new("下载图片").disabled(busy).on_click(
                    move |_, w, cx| {
                        let _ = download.update(cx, |v, cx| v.export_edit(false, w, cx));
                    },
                ))
            })
    }
}
