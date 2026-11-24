use super::*;
use gpui_kit::{assets::IconName, base::Button};
use std::time::{Duration, Instant};

const WHEEL_THRESHOLD: f32 = 40.;
const WHEEL_COOLDOWN: Duration = Duration::from_millis(250);

pub(super) struct Gallery {
    items: Arc<[Arc<crate::message_image::Picture>]>,
    pub(super) host: PictureHost,
    index: usize,
    request: Option<Task<()>>,
    error: Option<String>,
    last_wheel: Option<Instant>,
    last_switch: Option<Instant>,
    delta: f32,
}

impl Gallery {
    pub fn new(host: &PictureHost, picture: &Arc<crate::message_image::Picture>) -> Self {
        let index = host.gallery.iter().position(|p| Arc::ptr_eq(p, picture));
        let items = if index.is_some() {
            host.gallery.clone()
        } else {
            vec![picture.clone()].into()
        };
        Self {
            items,
            host: host.clone(),
            index: index.unwrap_or(0),
            request: None,
            error: None,
            last_wheel: None,
            last_switch: None,
            delta: 0.,
        }
    }
    pub fn ready(&self) -> bool {
        self.request.is_none() && self.error.is_none()
    }
    pub fn counter(&self) -> Option<String> {
        (self.items.len() > 1).then(|| format!("{} / {}", self.index + 1, self.items.len()))
    }
}

impl ImageViewer {
    fn navigate(&mut self, direction: isize, cx: &mut Context<Self>) {
        if self.saving || self.rotating.is_some() || self.editor.active {
            return;
        }
        let index = self
            .gallery
            .index
            .saturating_add_signed(direction)
            .min(self.gallery.items.len() - 1);
        if index == self.gallery.index {
            return;
        }
        self.gallery.index = index;
        self.load_selected(cx);
    }

    fn load_selected(&mut self, cx: &mut Context<Self>) {
        self.gallery.error = None;
        self.text_entry = None;
        self.gesture = None;
        self.style_menu = None;
        self.zoom = 1.;
        self.rotation = 0;
        self.pan = point(px(0.), px(0.));
        self.error = None;
        let picture = self.gallery.items[self.gallery.index].clone();
        let index = self.gallery.index;
        self.title = picture.name.clone();
        let renderer = cx.svg_renderer().clone();
        let api = self.gallery.host.api.clone();
        self.gallery.request = Some(cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { picture.load(api.as_ref(), renderer) })
                .await;
            let _ = view.update(cx, |v, cx| {
                if v.gallery.index != index {
                    return;
                }
                v.gallery.request = None;
                match result {
                    Ok(image) => {
                        cx.drop_image(v.displayed.clone(), None);
                        cx.drop_image(v.picture.render.clone(), None);
                        v.displayed = image.render.clone();
                        v.editor = edit::model::Editor::new(
                            image.render.size(0).width.0 as f32,
                            image.render.size(0).height.0 as f32,
                        );
                        v.picture = image;
                    }
                    Err(error) => v.gallery.error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn gallery_stage(
        &mut self,
        size: Size<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.editor.active && self.gallery.ready() {
            return self.edit_stage(size, w, cx);
        }
        let mut region = div()
            .id("image-gallery-stage")
            .relative()
            .w_full()
            .h(size.height)
            .min_h_0();
        if self.gallery.ready() {
            region = region.child(self.stage(size, cx));
        } else {
            let error = self.gallery.error.clone();
            region = region.child(
                v_flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .text_sm()
                    .text_color(white().opacity(0.7))
                    .child(error.clone().unwrap_or_else(|| "正在加载图片…".into()))
                    .when(error.is_some(), |s| {
                        s.child(
                            Button::new("gallery-retry")
                                .accessibility_label("重试加载当前图片")
                                .child("重试")
                                .on_click(cx.listener(|v, _, _, cx| v.load_selected(cx))),
                        )
                    }),
            );
        }
        if self.gallery.items.len() > 1 {
            region = region.child(self.navigation(cx));
        }
        region
            .on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| {
                v.gallery_scroll(e, cx);
            }))
            .into_any_element()
    }

    fn navigation(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.saving || self.rotating.is_some();
        let button = |id, label, icon| {
            controls::control(id, label, icon)
                .size(px(44.))
                .border_1()
                .border_color(white().opacity(0.1))
                .bg(black().opacity(0.55))
        };
        div()
            .absolute()
            .inset_0()
            .child(
                button("image-previous", "上一张图片", IconName::ChevronLeft)
                    .absolute()
                    .left_4()
                    .top(relative(0.5))
                    .disabled(busy || self.gallery.index == 0)
                    .on_click(cx.listener(|v, _, _, cx| v.navigate(-1, cx))),
            )
            .child(
                button("image-next", "下一张图片", IconName::ChevronRight)
                    .absolute()
                    .right_4()
                    .top(relative(0.5))
                    .disabled(busy || self.gallery.index + 1 == self.gallery.items.len())
                    .on_click(cx.listener(|v, _, _, cx| v.navigate(1, cx))),
            )
    }

    pub(super) fn gallery_scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) -> bool {
        if self.editor.active
            || self.gallery.items.len() < 2
            || self.saving
            || event.modifiers.control
            || event.modifiers.platform
            || event.modifiers.alt
        {
            return false;
        }
        let delta = event.delta.pixel_delta(px(16.));
        let delta = if delta.x.abs() > delta.y.abs() {
            -f32::from(delta.x)
        } else {
            -f32::from(delta.y)
        };
        if delta == 0. {
            return false;
        }
        cx.stop_propagation();
        let now = Instant::now();
        if self
            .gallery
            .last_wheel
            .is_none_or(|last| now.duration_since(last) > WHEEL_COOLDOWN)
            || self.gallery.delta * delta < 0.
        {
            self.gallery.delta = 0.;
        }
        self.gallery.last_wheel = Some(now);
        if self
            .gallery
            .last_switch
            .is_some_and(|last| now.duration_since(last) < WHEEL_COOLDOWN)
        {
            return true;
        }
        self.gallery.delta += delta;
        if self.gallery.delta.abs() >= WHEEL_THRESHOLD {
            self.gallery.delta = 0.;
            self.gallery.last_switch = Some(now);
            self.navigate(if delta > 0. { 1 } else { -1 }, cx);
        }
        true
    }

    pub(super) fn shortcuts(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.active
            || event.keystroke.modifiers.control
            || event.keystroke.modifiers.platform
            || event.keystroke.modifiers.alt
        {
            return;
        }
        match event.keystroke.key.as_str() {
            "left" => self.navigate(-1, cx),
            "right" => self.navigate(1, cx),
            _ if !self.gallery.ready() || self.saving || self.rotating.is_some() => return,
            "+" | "=" => self.zoom_to(self.zoom + ZOOM_STEP, cx),
            "-" | "_" => self.zoom_to(self.zoom - ZOOM_STEP, cx),
            "0" => self.zoom_to(1., cx),
            "r" | "R" => self.rotate(
                if event.keystroke.modifiers.shift {
                    -90
                } else {
                    90
                },
                cx,
            ),
            "d" | "D" => self.export_edit(false, w, cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}
