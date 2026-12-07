use std::ffi::c_void;

use windows::core::{IUnknown_Vtbl, Interface, GUID, HRESULT};

const APP_USER_MODEL: GUID = GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3);
const RELAUNCH_COMMAND: u32 = 2;
const RELAUNCH_ICON: u32 = 3;
const RELAUNCH_NAME: u32 = 4;
const APP_ID: u32 = 5;
const VT_LPWSTR: u16 = 31;

#[repr(C)]
struct PropertyKey {
    format: GUID,
    id: u32,
}

#[repr(C)]
struct StringVariant {
    kind: u16,
    reserved: [u16; 3],
    data: [usize; 2],
}

windows::core::define_interface!(
    WindowProperties,
    WindowPropertiesVtable,
    0x886d8eeb_8cf2_4446_8d02_cdba1dbdcf99
);

#[repr(C)]
pub struct WindowPropertiesVtable {
    base: IUnknown_Vtbl,
    get_count: usize,
    get_at: usize,
    get_value: usize,
    set_value:
        unsafe extern "system" fn(*mut c_void, *const PropertyKey, *const StringVariant) -> HRESULT,
    commit: unsafe extern "system" fn(*mut c_void) -> HRESULT,
}

#[link(name = "shell32")]
extern "system" {
    fn SHGetPropertyStoreForWindow(
        window: *mut c_void,
        interface: *const GUID,
        store: *mut *mut c_void,
    ) -> HRESULT;
}

impl WindowProperties {
    fn set_text(&self, id: u32, text: &str) -> windows::core::Result<()> {
        let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let key = PropertyKey {
            format: APP_USER_MODEL,
            id,
        };
        let value = StringVariant {
            kind: VT_LPWSTR,
            reserved: [0; 3],
            data: [text.as_ptr() as usize, 0],
        };
        // IPropertyStore::SetValue 同步复制字符串；缓冲区在调用返回前保持有效。
        unsafe { (self.vtable().set_value)(self.as_raw(), &key, &value).ok() }
    }
}

pub(super) fn configure(window: &tauri::Window<tauri::Wry>) -> Result<(), String> {
    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    let mut raw = std::ptr::null_mut();
    // 框架在窗口创建后的主线程回调中调用此函数，窗口句柄与 COM 环境已经就绪。
    unsafe { SHGetPropertyStoreForWindow(hwnd.0, &WindowProperties::IID, &mut raw) }
        .ok()
        .map_err(|error| error.to_string())?;
    if raw.is_null() {
        return Err("Windows returned an empty window property store".into());
    }
    let store = unsafe { WindowProperties::from_raw(raw) };
    if let Some(icon) = super::current()
        .icon_path
        .as_ref()
        .filter(|path| path.is_file())
    {
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        let command = format!("\"{}\"", executable.display());
        let resource = format!("{},0", icon.display());
        // 三项重启属性一并设置，让固定入口和运行按钮读取安装品牌的图标与名称。
        for (key, text) in [
            (RELAUNCH_COMMAND, command.as_str()),
            (RELAUNCH_ICON, resource.as_str()),
            (RELAUNCH_NAME, super::name()),
        ] {
            store
                .set_text(key, text)
                .map_err(|error| error.to_string())?;
        }
    }
    // 最后设置 AppUserModelID，通知任务栏按已就绪的品牌属性刷新。
    store
        .set_text(APP_ID, super::identifier())
        .map_err(|error| error.to_string())?;
    unsafe { (store.vtable().commit)(store.as_raw()) }
        .ok()
        .map_err(|error| error.to_string())
}
