use gpui_kit::RenderImage;
use std::{ffi::c_void, sync::{Arc, atomic::{AtomicBool, Ordering}}};
type Handle = *mut c_void;
const CLIENT_ONLY: u32 = 1;
const FULL_CONTENT: u32 = 2;
const MAX_PIXELS: usize = 16 * 1024 * 1024;
const BLUR_RADIUS: f32 = 4.;
const SAMPLE_STEP: u32 = 2;
const MAX_BLUR_PIXELS: usize = 640 * 480;
#[repr(C)]
#[derive(Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[repr(C)]
struct BitmapInfo {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    bytes: u32,
    x_resolution: i32,
    y_resolution: i32,
    colors: u32,
    important: u32,
}
#[link(name = "user32")]
extern "system" {
    fn GetClientRect(hwnd: Handle, rect: *mut Rect) -> i32;
    fn IsWindow(hwnd: Handle) -> i32;
    fn GetDC(hwnd: Handle) -> Handle;
    fn ReleaseDC(hwnd: Handle, dc: Handle) -> i32;
    fn PrintWindow(hwnd: Handle, dc: Handle, flags: u32) -> i32;
    fn SetThreadDpiAwarenessContext(context: Handle) -> Handle;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: Handle) -> Handle;
    fn CreateDIBSection(
        dc: Handle,
        info: *const BitmapInfo,
        usage: u32,
        bits: *mut *mut c_void,
        section: Handle,
        offset: u32,
    ) -> Handle;
    fn SelectObject(dc: Handle, object: Handle) -> Handle;
    fn DeleteObject(object: Handle) -> i32;
    fn DeleteDC(dc: Handle) -> i32;
}
struct DpiScope(Handle);
impl Drop for DpiScope {
    fn drop(&mut self) {
        unsafe {
            SetThreadDpiAwarenessContext(self.0);
        }
    }
}
struct Capture {
    hwnd: Handle,
    source: Handle,
    target: Handle,
    bitmap: Handle,
    previous: Handle,
}
impl Drop for Capture {
    fn drop(&mut self) {
        unsafe {
            if !self.previous.is_null() {
                SelectObject(self.target, self.previous);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.target.is_null() {
                DeleteDC(self.target);
            }
            if !self.source.is_null() {
                ReleaseDC(self.hwnd, self.source);
            }
        }
    }
}
pub(super) fn blur((window, scale): (isize, f32), (clean_frame, pixels_ready): (&AtomicBool, &AtomicBool)) -> Option<Arc<RenderImage>> {
    if !clean_frame.load(Ordering::Acquire) { return None; }
    let _dpi = DpiScope(unsafe { SetThreadDpiAwarenessContext((-4isize) as Handle) });
    let hwnd = window as Handle;
    let (source, step) = unsafe { pixels(hwnd, clean_frame, pixels_ready) }?;
    let blurred = image::imageops::fast_blur(&source, BLUR_RADIUS * scale / step as f32);
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(blurred)])))
}
unsafe fn pixels(hwnd: Handle, clean_frame: &AtomicBool, pixels_ready: &AtomicBool) -> Option<(image::RgbaImage,u32)> {
    let mut rect = Rect::default();
    if IsWindow(hwnd) == 0 || GetClientRect(hwnd, &mut rect) == 0 {
        return None;
    }
    let (width, height) = (
        u32::try_from(rect.right).ok()?,
        u32::try_from(rect.bottom).ok()?,
    );
    let length = (width as usize).checked_mul(height as usize)?;
    if length == 0 || length > MAX_PIXELS {
        return None;
    }
    let mut capture = Capture {
        hwnd,
        source: GetDC(hwnd),
        target: std::ptr::null_mut(),
        bitmap: std::ptr::null_mut(),
        previous: std::ptr::null_mut(),
    };
    if capture.source.is_null() {
        return None;
    }
    capture.target = CreateCompatibleDC(capture.source);
    if capture.target.is_null() {
        return None;
    }
    let info = BitmapInfo::new(width, height);
    let mut bits = std::ptr::null_mut();
    capture.bitmap = CreateDIBSection(capture.source, &info, 0, &mut bits, std::ptr::null_mut(), 0);
    if capture.bitmap.is_null() || bits.is_null() {
        return None;
    }
    capture.previous = SelectObject(capture.target, capture.bitmap);
    if PrintWindow(hwnd, capture.target, CLIENT_ONLY | FULL_CONTENT) == 0
        || !clean_frame.load(Ordering::Acquire) {
        return None;
    }
    // 此后只处理已经复制的像素。窗口可以呈现下一帧，不必等待缩采样和模糊完成。
    pixels_ready.store(true, Ordering::Release);
    let data = std::slice::from_raw_parts(bits.cast::<u8>(), length * 4);
    let frame = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(width, height, data)?;
    // 保留快照时只需要模糊背景，直接从 DIB 缩采样，省去原尺寸的图像副本和纹理。
    let step = ((length as f64 / MAX_BLUR_PIXELS as f64).sqrt().ceil() as u32).max(SAMPLE_STEP);
    let mut small = image::imageops::thumbnail(&frame, width.div_ceil(step), height.div_ceil(step));
    for pixel in small.pixels_mut() {
        pixel[3] = 255;
    }
    Some((small,step))
}

impl BitmapInfo {
    fn new(width: u32, height: u32) -> Self {
        Self {
            size: 40,
            width: width as i32,
            height: -(height as i32),
            planes: 1,
            bit_count: 32,
            compression: 0,
            bytes: 0,
            x_resolution: 0,
            y_resolution: 0,
            colors: 0,
            important: 0,
        }
    }
}
