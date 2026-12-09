use gpui_kit::{App, Global, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::c_void;

type Handle = *mut c_void;
const ALREADY_EXISTS: u32 = 183;
const STARTUP_WAIT_MS: u32 = 15_000;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateEventW(attributes: Handle, manual: i32, initial: i32, name: *const u16) -> Handle;
    fn GetLastError() -> u32;
    fn WaitForSingleObject(handle: Handle, timeout: u32) -> u32;
    fn SetEvent(handle: Handle) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn SetPropW(window: Handle, name: *const u16, value: Handle) -> i32;
    fn GetPropW(window: Handle, name: *const u16) -> Handle;
    fn EnumWindows(callback: unsafe extern "system" fn(Handle, isize) -> i32, data: isize) -> i32;
    fn IsIconic(window: Handle) -> i32;
    fn ShowWindowAsync(window: Handle, command: i32) -> i32;
    fn SetForegroundWindow(window: Handle) -> i32;
}

pub(super) struct WorkspaceInstance {
    ready: Handle,
    marker: Vec<u16>,
}
impl Global for WorkspaceInstance {}

impl WorkspaceInstance {
    pub fn acquire() -> std::io::Result<Option<Self>> {
        let port = std::env::var("IYW_GPUI_SERVICE_PORT").ok()
            .and_then(|s| s.parse::<u16>().ok()).unwrap_or_default();
        let marker: Vec<u16> = format!("Local\\{}.gpui.workspace.{port}", crate::desktop_brand::identifier())
            .encode_utf16().chain(Some(0)).collect();
        let ready = unsafe { CreateEventW(std::ptr::null_mut(), 1, 0, marker.as_ptr()) };
        if ready.is_null() { return Err(std::io::Error::last_os_error()); }
        let exists = unsafe { GetLastError() } == ALREADY_EXISTS;
        let instance = Self { ready, marker };
        if exists {
            unsafe {
                WaitForSingleObject(ready, STARTUP_WAIT_MS);
                EnumWindows(activate, instance.marker.as_ptr() as isize);
            }
            return Ok(None);
        }
        Ok(Some(instance))
    }

    pub fn window_ready(window: &Window, cx: &App) {
        let Some(instance) = cx.try_global::<Self>() else { return };
        let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
        let RawWindowHandle::Win32(native) = handle.as_raw() else { return };
        unsafe {
            if SetPropW(native.hwnd.get() as Handle, instance.marker.as_ptr(), 1usize as Handle) != 0 {
                SetEvent(instance.ready);
            }
        }
    }
}

unsafe extern "system" fn activate(window: Handle, marker: isize) -> i32 {
    if unsafe { GetPropW(window, marker as *const u16) }.is_null() { return 1; }
    unsafe {
        let command = if IsIconic(window) != 0 { 9 } else { 5 }; // SW_RESTORE / SW_SHOW
        ShowWindowAsync(window, command);
        SetForegroundWindow(window);
    }
    0
}

impl Drop for WorkspaceInstance {
    fn drop(&mut self) { unsafe { CloseHandle(self.ready); } }
}
