use crate::{service::Service, workspace::Workspace};
use gpui_kit::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde::Deserialize;
use std::error::Error;
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_RESTORE};
#[path = "tray_actions.rs"]
mod actions;
#[path = "tray_menu.rs"]
mod menu;

#[derive(Clone, Deserialize)]
pub(super) struct Recent {
    id: i32,
    name: String,
}
pub(crate) struct NativeTray {
    icon: TrayIcon,
    recent: Vec<Recent>,
    revision: u64,
    side: u32,
    signature: Vec<(i32, String)>,
}
impl Global for NativeTray {}

pub fn install(
    (handle, owner): (AnyWindowHandle, Option<WeakEntity<Workspace>>),
    cx: &mut App,
) -> Result<(), Box<dyn Error>> {
    let side = icon_side();
    let tray = TrayIconBuilder::new()
        .with_id("iyw-claw-tray")
        .with_icon(raster(side, cx)?)
        .with_tooltip(menu::tooltip())
        .with_menu(Box::new(menu::build(&[])?))
        .with_menu_on_left_click(false)
        .build()?;
    let (sender, receiver) = async_channel::unbounded::<String>();
    let show = sender.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if matches!(
            event,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        ) {
            let _ = show.try_send("tray:show".into());
        }
    }));
    tray_icon::menu::MenuEvent::set_event_handler(Some(
        move |event: tray_icon::menu::MenuEvent| {
            if event.id.0.starts_with("tray:") {
                let _ = sender.try_send(event.id.0);
            }
        },
    ));
    cx.spawn(async move |cx| {
        while let Ok(action) = receiver.recv().await {
            let owner = owner.clone();
            if handle
                .update(cx, |_, w, cx| {
                    if action == "tray:quit" {
                        cx.quit();
                        return;
                    }
                    set_visible(w, true);
                    w.activate_window();
                    if let Some(owner) = owner {
                        let _ = owner.update(cx, |s, cx| s.tray_action(&action, w, cx));
                    }
                })
                .is_err()
            {
                break;
            }
        }
    })
    .detach();
    cx.set_global(NativeTray {
        icon: tray,
        recent: vec![],
        revision: 0,
        side,
        signature: vec![],
    });
    refresh_recent(cx);
    Ok(())
}
pub(crate) fn available(cx: &App) -> bool {
    cx.has_global::<NativeTray>()
}
pub(crate) fn refresh(cx: &App) {
    if let Some(tray) = cx.try_global::<NativeTray>() {
        match menu::build(&tray.recent) {
            Ok(menu) => tray.icon.set_menu(Some(Box::new(menu))),
            Err(error) => eprintln!("刷新系统托盘菜单失败：{error}"),
        }
        let _ = tray.icon.set_tooltip(Some(menu::tooltip()));
    }
}
pub(crate) fn refresh_recent(cx: &mut App) {
    if !available(cx) {
        return;
    }
    let Ok(api) = Service::local() else {
        return;
    };
    let revision = {
        let tray = cx.global_mut::<NativeTray>();
        tray.revision += 1;
        tray.revision
    };
    let task = api.read_async::<Vec<Recent>>(
        cx.background_executor(),
        "load_folder_history",
        serde_json::json!({}),
    );
    cx.spawn(async move |cx| {
        let Ok(mut recent) = task.await else {
            return;
        };
        recent.truncate(5);
        let _ = cx.update(|cx| {
            let tray = cx.global_mut::<NativeTray>();
            if tray.revision != revision {
                return;
            }
            let signature = recent
                .iter()
                .map(|r| (r.id, r.name.clone()))
                .collect::<Vec<_>>();
            if tray.signature == signature {
                return;
            }
            tray.signature = signature;
            tray.recent = recent;
            refresh(cx);
        });
    })
    .detach();
}
pub(crate) fn refresh_icon(cx: &mut App) {
    let side = icon_side();
    if cx.try_global::<NativeTray>().is_none_or(|t| t.side == side) {
        return;
    }
    if let Ok(icon) = raster(side, cx) {
        let tray = cx.global_mut::<NativeTray>();
        if tray.icon.set_icon(Some(icon)).is_ok() {
            tray.side = side;
        }
    }
}
fn icon_side() -> u32 {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDpiForSystem() -> u32;
    }
    let dpi = unsafe { GetDpiForSystem() }.max(96);
    (16 * dpi / 96).clamp(16, 64)
}
fn raster(side: u32, cx: &App) -> Result<Icon, Box<dyn Error>> {
    if !crate::desktop_brand::custom_logo() {
        let svg = cx
            .svg_renderer()
            .parse_svg(include_bytes!("../../public/icon.svg"))?;
        let frame = cx.svg_renderer().render_parsed(
            &svg,
            SvgSize::ExactSize(size(DevicePixels(side as i32), DevicePixels(side as i32))),
        )?;
        let mut rgba = frame.as_bytes(0).ok_or("托盘图标没有像素")?.to_vec();
        for pixel in rgba.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        return Ok(Icon::from_rgba(rgba, side, side)?);
    }
    let pixels = image::load_from_memory(crate::desktop_brand::png())?
        .resize_exact(side, side, image::imageops::FilterType::Lanczos3)
        .into_rgba8();
    Ok(Icon::from_rgba(pixels.into_raw(), side, side)?)
}
pub fn set_visible(window: &Window, visible: bool) {
    if let Ok(handle) = HasWindowHandle::window_handle(window) {
        if let RawWindowHandle::Win32(native) = handle.as_raw() {
            unsafe {
                ShowWindow(
                    native.hwnd.get() as _,
                    if visible { SW_RESTORE } else { SW_HIDE },
                );
            }
        }
    }
}
