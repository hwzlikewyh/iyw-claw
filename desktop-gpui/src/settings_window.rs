use super::*;

const WIDTH: f32 = 1120.;
const HEIGHT: f32 = 760.;
pub(crate) struct SettingsWindow {
    window: AnyWindowHandle,
    page: WeakEntity<Settings>,
}

impl SettingsWindow {
    pub(crate) fn close(self, cx: &mut App) {
        // 先解除归属，再延后关闭，避免释放回调重新激活正在关闭的主窗口。
        cx.defer(move |cx| {
            let _ = self.window.update(cx, |_, w, _| w.remove_window());
        });
    }
    pub(crate) fn sync_preferences(&self, script: String, cx: &mut App) {
        let page = self.page.clone();
        cx.defer(move |cx| {
            let Some(settings) = page.upgrade() else {
                return;
            };
            if let Some(web) = &settings.read(cx).web {
                let _ = web.read(cx).raw().evaluate_script(&script);
            }
        });
    }
}

impl Workspace {
    pub(crate) fn bind_settings_lifetime(&self, w: &Window, cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        w.on_window_should_close(cx, move |w, cx| {
            let _ = owner.update(cx, |s, cx| s.close_settings_window(cx));
            #[cfg(windows)]
            if crate::tray::available(cx){crate::tray::set_visible(w,false);return false;}
            true
        });
        cx.on_release(|s, cx| s.close_settings_window(cx)).detach();
    }

    fn close_settings_window(&mut self, cx: &mut App) {
        self.opening_settings.take();
        if let Some(settings) = self.settings_window.take() {
            settings.close(cx);
        }
    }

    pub fn settings(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.open_settings_section("appearance", w, cx);
    }
    pub(crate) fn open_settings_section(
        &mut self,
        key: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(api) = self.api.clone() else { return };
        let section = Section::from_key(key);
        let owner = cx.weak_entity();
        let main = w.window_handle();
        let display = w.display(cx).map(|d| d.id());
        // 窗口创建和激活均在工作台借用结束后进行。
        w.defer(cx, move |_, cx| {
            let Some(workspace) = owner.upgrade() else {
                return;
            };
            let existing = workspace
                .read(cx)
                .settings_window
                .as_ref()
                .map(|s| (s.window, s.page.clone()));
            if let Some((handle, page)) = existing {
                if handle
                    .update(cx, |_, w, cx| {
                        let ok = page
                            .update(cx, |s, cx| {
                                if s.section.key != section.key || s.drawer {
                                    s.activate(section, w, cx);
                                }
                            })
                            .is_ok();
                        #[cfg(windows)]
                        restore(w);
                        w.activate_window();
                        ok
                    })
                    .unwrap_or(false)
                {
                    return;
                }
            }
            let options = crate::window_geometry::options(
                display,
                (size(px(WIDTH), px(HEIGHT)), size(px(720.), px(540.))),
                cx,
            );
            if workspace.update(cx, |s, _| {
                if let Some((_, target)) = &mut s.opening_settings {
                    *target = section.key;
                    return true;
                }
                false
            }) { return; }
            let marker = cx.new(|_| ());
            let pending = marker.downgrade();
            workspace.update(cx, |s, _| s.opening_settings = Some((marker, section.key)));
            crate::window_geometry::open(options, cx, move |w, cx| {
                w.set_window_title(crate::native_language::label("SettingsShell",&["title"]).unwrap_or("设置"));
                cx.new(|cx| Settings::new((owner,main), api, section, w, cx))
            }, move |window, cx| {
            if pending.upgrade().is_none() {
                if let Ok((win, _)) = window { let _ = win.update(cx, |_, w, _| w.remove_window()); }
                return;
            }
            workspace.update(cx, |s, cx| {
            let target = s.opening_settings.take().map(|(_, key)| key);
            match window {
                Ok((window, page)) => {
                    s.settings_window = Some(SettingsWindow {
                        window,
                        page: page.downgrade(),
                    });
                    if let Some(key) = target.filter(|key| *key != section.key) {
                        let page = page.clone();
                        cx.defer(move |cx| { let _ = window.update(cx, |_, w, cx| {
                            page.update(cx, |s, cx| s.activate(Section::from_key(key), w, cx));
                        }); });
                    }
                    cx.observe_release(&page, move |s, _, cx| {
                        if s.settings_window
                            .as_ref()
                            .is_some_and(|active| active.window == window)
                        {
                            s.settings_window = None;
                            let _ = main.update(cx, |_, w, _| w.activate_window());
                        }
                    })
                    .detach();
                }
                Err(error) => {
                    s.status = format!("打开设置窗口失败：{error}");
                    cx.notify();
                }
            }});
            });
        });
    }
}
#[cfg(windows)]
fn restore(w: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, ShowWindow, SW_RESTORE};
    if let Ok(handle) = HasWindowHandle::window_handle(w) {
        if let RawWindowHandle::Win32(native) = handle.as_raw() {
            let hwnd = native.hwnd.get() as _;
            unsafe {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
            }
        }
    }
}
