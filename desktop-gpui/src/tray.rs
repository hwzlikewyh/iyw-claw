use gpui_kit::{AnyWindowHandle, App, Global, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::error::Error;
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_RESTORE};

pub struct NativeTray {
    _icon: TrayIcon,
}

impl Global for NativeTray {}

pub fn install(handle: AnyWindowHandle, cx: &mut App) -> Result<(), Box<dyn Error>> {
    let pixels =
        image::load_from_memory(crate::desktop_brand::png())?
            .resize_exact(32,32,image::imageops::FilterType::Lanczos3).into_rgba8();
    let (width, height) = pixels.dimensions();
    let icon = Icon::from_rgba(pixels.into_raw(), width, height)?;
    let tray = TrayIconBuilder::new()
        .with_icon(icon)
        .with_tooltip(format!("{} · 单击恢复窗口",crate::desktop_brand::name()))
        .build()?;
    let (sender, receiver) = async_channel::bounded(1);
    TrayIconEvent::set_event_handler(Some(move |event| {
        if matches!(
            event,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        ) {
            let _ = sender.try_send(());
        }
    }));
    cx.spawn(async move |cx| {
        while receiver.recv().await.is_ok() {
            if handle
                .update(cx, |_, window, _| {
                    set_visible(window, true);
                    window.activate_window();
                })
                .is_err()
            {
                break;
            }
        }
    })
    .detach();
    cx.set_global(NativeTray { _icon: tray });
    Ok(())
}

pub fn set_visible(window: &Window, visible: bool) {
    if let Ok(handle) = HasWindowHandle::window_handle(window) {
        if let RawWindowHandle::Win32(native) = handle.as_raw() {
            unsafe {
                ShowWindow(
                    native.hwnd.get() as _,
                    if visible { SW_RESTORE } else { SW_HIDE },
                )
            };
        }
    }
}
