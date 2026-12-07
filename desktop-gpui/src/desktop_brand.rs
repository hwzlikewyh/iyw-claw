use gpui_kit::{App, Global, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::OnceLock;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, MessageBoxW, SendMessageW, HICON, ICON_BIG, ICON_SMALL,
    LR_DEFAULTCOLOR, MB_ICONERROR, MB_OK, WM_SETICON,
};

// 与正式桌面端共用安装配置解析、PNG 校验及路径约束。
#[allow(dead_code)]
#[path = "../../src-tauri/src/brand_runtime.rs"]
mod runtime;
static BRAND: OnceLock<Result<runtime::Brand, String>> = OnceLock::new();
const ICON_RESOURCE_VERSION: u32 = 0x00030000;
const LARGE_ICON_SIZE: u32 = 256;
const SMALL_ICON_SIZE: f32 = 16.;

pub(crate) fn initialize() -> Result<(), String> {
    let brand = BRAND
        .get_or_init(runtime::load)
        .as_ref()
        .map_err(Clone::clone)?;
    let app_id: Vec<u16> = brand.identifier.encode_utf16().chain(Some(0)).collect();
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
    }
    let result = unsafe { SetCurrentProcessExplicitAppUserModelID(app_id.as_ptr()) };
    if result < 0 {
        return Err(format!("设置品牌任务栏身份失败：{result:#x}"));
    }
    Ok(())
}
fn current() -> &'static runtime::Brand {
    BRAND
        .get()
        .expect("brand initialized before UI")
        .as_ref()
        .expect("brand initialization succeeded")
}
pub(crate) fn identifier() -> &'static str { &current().identifier }
pub(crate) fn name() -> &'static str {
    &current().name
}
pub(crate) fn png() -> &'static [u8] {
    current()
        .logo
        .as_deref()
        .unwrap_or(include_bytes!("../../src-tauri/icons/128x128@2x.png"))
}
pub(crate) fn custom_logo() -> bool { current().logo.is_some() }
pub(crate) fn observe_scale<T:'static>(window:&mut Window,cx:&mut gpui_kit::Context<T>) {
    let mut scale=window.scale_factor();
    cx.observe_window_bounds(window,move|_,window,cx|{
        let next=window.scale_factor();
        crate::tray::refresh_icon(cx);
        if next==scale{return;}
        scale=next;
        if let Err(error)=apply(window,cx){eprintln!("更新窗口图标缩放失败：{error}");}
    }).detach();
}
pub(crate) fn startup_error(error: &str) {
    eprintln!("品牌初始化失败：{error}");
    let message: Vec<u16> = format!("无法读取安装品牌配置，应用未启动。\n{error}")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let title: Vec<u16> = "启动失败".encode_utf16().chain(Some(0)).collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}
struct IconHandle(HICON);
impl Drop for IconHandle {
    fn drop(&mut self) {
        unsafe {
            DestroyIcon(self.0);
        }
    }
}
struct Icons {
    large: IconHandle,
    small: std::collections::HashMap<u32, IconHandle>,
}
impl Global for Icons {}

pub(crate) fn apply(window: &Window, cx: &mut App) -> Result<(), String> {
    if !cx.has_global::<Icons>() {
        let image = image::load_from_memory_with_format(png(), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        let large = create_icon(&image, LARGE_ICON_SIZE)?;
        cx.set_global(Icons { large, small: Default::default() });
    }
    let small_side = (SMALL_ICON_SIZE * window.scale_factor()).round().max(1.) as u32;
    if !cx.global::<Icons>().small.contains_key(&small_side) {
        let image = image::load_from_memory_with_format(png(), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        let icon = create_icon(&image, small_side)?;
        cx.global_mut::<Icons>().small.insert(small_side, icon);
    }
    let handle = HasWindowHandle::window_handle(window).map_err(|e| e.to_string())?;
    let RawWindowHandle::Win32(native) = handle.as_raw() else {
        return Ok(());
    };
    let icons = cx.global::<Icons>();
    unsafe {
        SendMessageW(
            native.hwnd.get() as _,
            WM_SETICON,
            ICON_BIG as usize,
            icons.large.0 as isize,
        );
        SendMessageW(
            native.hwnd.get() as _,
            WM_SETICON,
            ICON_SMALL as usize,
            icons.small[&small_side].0 as isize,
        );
    }
    Ok(())
}
fn create_icon(image: &image::DynamicImage, side: u32) -> Result<IconHandle, String> {
    // Win32 图标资源为自底向上的 BGRA 位图，后附按 32 位对齐的透明掩码。
    let pixels = image
        .resize_exact(side, side, image::imageops::FilterType::Lanczos3)
        .into_rgba8();
    let bitmap_size = side * side * 4;
    let mask_size = side.div_ceil(32) * 4 * side;
    let mut bytes = Vec::with_capacity((40 + bitmap_size + mask_size) as usize);
    for value in [40, side, side * 2] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&32u16.to_le_bytes());
    for value in [0, bitmap_size, 0, 0, 0, 0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    for y in (0..side).rev() {
        for x in 0..side {
            let [r, g, b, a] = pixels.get_pixel(x, y).0;
            bytes.extend_from_slice(&[b, g, r, a]);
        }
    }
    bytes.resize((40 + bitmap_size + mask_size) as usize, 0);
    let icon = unsafe {
        CreateIconFromResourceEx(
            bytes.as_ptr(),
            bytes.len() as u32,
            1,
            ICON_RESOURCE_VERSION,
            side as i32,
            side as i32,
            LR_DEFAULTCOLOR,
        )
    };
    if icon.is_null() {
        Err(format!(
            "创建品牌窗口图标失败：{}",
            std::io::Error::last_os_error()
        ))
    } else {
        Ok(IconHandle(icon))
    }
}
