use gpui_kit::*;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
#[cfg(target_os = "windows")]
#[path = "dialog_capture.rs"]
mod capture;
const CAPTURE_LIMIT: Duration = Duration::from_millis(120);

#[derive(Default)]
pub(super) struct Backdrop {
    pub(super) pending: bool,
    image: Option<Arc<RenderImage>>,
    size: Size<Pixels>,
}
impl Backdrop {
    pub(super) fn start(view: &Entity<super::NativeDialog>, w: &Window, cx: &mut App) {
        #[cfg(target_os = "windows")]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let Ok(handle) = HasWindowHandle::window_handle(w) else {
                return;
            };
            let RawWindowHandle::Win32(handle) = handle.as_raw() else {
                return;
            };
            let (hwnd, scale, viewport) = (handle.hwnd.get(), w.scale_factor(), w.viewport_size());
            view.update(cx, |s, _| {
                s.backdrop.pending = true;
                s.backdrop.size = viewport;
            });
            let weak = view.downgrade();
            let frame = cx
                .background_executor()
                .spawn(async move { capture::blur(hwnd, scale) });
            cx.spawn(async move |cx| {
                let image = frame.await;
                let _ = weak.update(cx, |s, cx| {
                    if !s.backdrop.pending {
                        return;
                    }
                    s.backdrop.pending = false;
                    s.backdrop.image = image;
                    s.opened = Instant::now();
                    cx.notify();
                });
            })
            .detach();
            let weak = view.downgrade();
            cx.spawn(async move |cx| {
                cx.background_executor().timer(CAPTURE_LIMIT).await;
                let _ = weak.update(cx, |s, cx| {
                    if s.backdrop.pending {
                        s.backdrop.pending = false;
                        s.opened = Instant::now();
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }
    pub(super) fn render(&self, (opacity, visibility): (f32, f32), w: &Window) -> Div {
        let mut content = div().absolute().inset_0();
        if let Some(image) = self
            .image
            .as_ref()
            .filter(|_| self.size == w.viewport_size())
        {
            content = content.child(
                img(image.clone())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Fill)
                    .opacity(visibility),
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
        if let Some(image) = self.image.take() {
            cx.drop_image(image, None);
        }
    }
}
