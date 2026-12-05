use gpui_kit::*;
use gpui_webview::WebView;
use std::ffi::c_void;
use std::{cell::Cell, rc::Rc};
use wry::WebViewExtWindows;

#[link(name = "gdi32")]
extern "system" {
    fn CreateRoundRectRgn(
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        width: i32,
        height: i32,
    ) -> *mut c_void;
    fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> *mut c_void;
    fn CombineRgn(target: *mut c_void, a: *mut c_void, b: *mut c_void, mode: i32) -> i32;
    fn DeleteObject(object: *mut c_void) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn SetWindowRgn(hwnd: *mut c_void, region: *mut c_void, redraw: i32) -> i32;
}

pub(crate) type ClipStamp = Rc<Cell<Option<[i32; 7]>>>;

#[derive(Clone, Copy)]
pub(crate) enum Corners {
    All(f32),
    Bottom(f32),
}

impl Corners {
    fn pixels(self, scale: f32) -> (i32, i32) {
        let radius = match self {
            Self::All(r) | Self::Bottom(r) => (r * scale).round() as i32,
        };
        let top = match self {
            Self::All(_) => 0,
            Self::Bottom(_) => -radius,
        };
        (radius, top)
    }
}

pub(crate) fn clip(
    web: Entity<WebView>,
    corners: Corners,
    (stamp, occlusion): (ClipStamp, Option<Rc<Cell<Option<Bounds<Pixels>>>>>),
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, w, cx| {
            let view = web.read(cx);
            let document = view.bounds();
            let visible = bounds.intersect(&w.content_mask().bounds);
            let scale = w.scale_factor();
            let size = (
                f32::from(document.size.width) * scale,
                f32::from(document.size.height) * scale,
            );
            let rect = pixel_rect(visible, document, scale);
            let (radius, top) = corners.pixels(scale);
            let next = [
                size.0.round() as i32,
                size.1.round() as i32,
                radius,
                rect[0],
                rect[1],
                rect[2],
                rect[3],
            ];
            if stamp.get() == Some(next) {
                return;
            }
            let controller = view.raw().controller();
            let mut hwnd = Default::default();
            // 复用 Wry 自己的子窗口，区域由 Windows 接管；不修改主窗口。
            if unsafe { controller.ParentWindow(&mut hwnd) }.is_ok() {
                let excluded = occlusion
                    .as_ref()
                    .and_then(|bounds| bounds.get())
                    .map(|bounds| pixel_rect(bounds, document, scale));
                if apply(hwnd.0, (size, radius, top), (rect, excluded)) {
                    stamp.set(Some(next));
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

fn apply(
    hwnd: *mut c_void,
    ((width, height), r, top): ((f32, f32), i32, i32),
    (clip, excluded): ([i32; 4], Option<[i32; 4]>),
) -> bool {
    if hwnd.is_null() || width <= 0. || height <= 0. {
        return false;
    }
    unsafe {
        let rounded = if r == 0 {
            CreateRectRgn(0, 0, width.round() as i32, height.round() as i32)
        } else {
            CreateRoundRectRgn(
                0,
                top,
                width.round() as i32 + 1,
                height.round() as i32 + 1,
                r * 2,
                r * 2,
            )
        };
        let visible = CreateRectRgn(clip[0], clip[1], clip[2], clip[3]);
        if rounded.is_null() || visible.is_null() {
            if !rounded.is_null() {
                DeleteObject(rounded);
            }
            if !visible.is_null() {
                DeleteObject(visible);
            }
            return false;
        }
        const INTERSECT_REGIONS: i32 = 1;
        CombineRgn(rounded, rounded, visible, INTERSECT_REGIONS);
        DeleteObject(visible);
        subtract(rounded, excluded);
        if SetWindowRgn(hwnd, rounded, 0) == 0 {
            DeleteObject(rounded);
            return false;
        }
        true
    }
}

fn pixel_rect(bounds: Bounds<Pixels>, document: Bounds<Pixels>, scale: f32) -> [i32; 4] {
    let offset = bounds.origin - document.origin;
    [
        f32::from(offset.x),
        f32::from(offset.y),
        f32::from(offset.x + bounds.size.width),
        f32::from(offset.y + bounds.size.height),
    ]
    .map(|value| (value * scale).round() as i32)
}

unsafe fn subtract(region: *mut c_void, excluded: Option<[i32; 4]>) {
    if let Some([left, top, right, bottom]) = excluded {
        let hole = CreateRectRgn(left, top, right, bottom);
        if !hole.is_null() {
            const SUBTRACT_REGION: i32 = 4;
            CombineRgn(region, region, hole, SUBTRACT_REGION);
            DeleteObject(hole);
        }
    }
}
