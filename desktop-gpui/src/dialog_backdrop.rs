use gpui_kit::*;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::time::{Duration, Instant};
#[cfg(target_os = "windows")]
#[path = "dialog_capture.rs"]
mod capture;
// 截图最多等待一个 60 Hz 帧，超时直接用遮罩，避免阻塞首帧和焦点。
const CAPTURE_LIMIT: Duration = Duration::from_millis(16);

#[derive(Default)]
pub(super) struct Backdrop {
    clean_frame: Arc<AtomicBool>,
    pixels_ready: Arc<AtomicBool>,
    capture_started: Option<Instant>,
    image: Option<Arc<RenderImage>>,
    ready_at: Option<Instant>,
    size: Size<Pixels>,
}
impl Backdrop {
    pub(super) fn start(view: &Entity<super::NativeDialog>, w: &Window, cx: &mut App) {
        #[cfg(target_os = "windows")]
        {
            if !w.is_visible() || cx.reduce_motion() { return; }
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let Ok(handle) = HasWindowHandle::window_handle(w) else {
                return;
            };
            let RawWindowHandle::Win32(handle) = handle.as_raw() else {
                return;
            };
            let (hwnd, scale, viewport) = (handle.hwnd.get(), w.scale_factor(), w.viewport_size());
            let (clean_frame, pixels_ready) = view.update(cx, |s, _| {
                s.backdrop.size = viewport;
                s.backdrop.clean_frame.store(true, Ordering::Release);
                s.backdrop.capture_started = Some(Instant::now());
                (s.backdrop.clean_frame.clone(), s.backdrop.pixels_ready.clone())
            });
            let weak = view.downgrade();
            let frame = cx
                .background_executor()
                .spawn(async move { capture::blur((hwnd, scale), (&clean_frame, &pixels_ready)) });
            cx.spawn(async move |cx| {
                let image = frame.await;
                let _ = weak.update(cx, |s, cx| {
                    s.backdrop.capture_started = None;
                    if s.is_closing() {
                        return;
                    }
                    s.backdrop.ready_at = image.as_ref().map(|_| Instant::now());
                    s.backdrop.image = image;
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub(super) fn waiting_for_pixels(&mut self, w: &Window) -> bool {
        let Some(start) = self.capture_started else { return false; };
        if self.pixels_ready.load(Ordering::Acquire) || start.elapsed() >= CAPTURE_LIMIT || !w.is_visible() {
            self.capture_started = None;
            return false;
        }
        w.request_animation_frame();
        true
    }
    pub(super) fn render(&self, (opacity, visibility): (f32, f32), w: &Window, cx: &App) -> Div {
        // 首次可见绘制后，新的窗口截图可能已包含弹窗本身。
        if visibility > 0. {
            self.clean_frame.store(false, Ordering::Release);
        }
        let mut content = div().absolute().inset_0();
        if let Some(image) = self
            .image
            .as_ref()
            .filter(|_| self.size == w.viewport_size())
        {
            let mix = self.ready_at.filter(|_| w.is_visible() && !cx.reduce_motion())
                .map_or(1., |at| (at.elapsed().as_secs_f32() / super::DURATION.as_secs_f32()).min(1.));
            if mix < 1. && visibility == 1. { w.request_animation_frame(); }
            content = content.child(
                img(image.clone())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Fill)
                    .opacity(visibility.min(mix)),
            );
        }
        content.child(
            div()
                .absolute()
                .inset_0()
                .bg(black().opacity(opacity * visibility)),
        )
    }
    pub(super) fn release(&mut self, cx: &mut App) {
        self.clean_frame.store(false, Ordering::Release);
        if let Some(image) = self.image.take() {
            cx.drop_image(image, None);
        }
    }
}
