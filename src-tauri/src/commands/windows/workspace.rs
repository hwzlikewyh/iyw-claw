//! Windows 工作区的唤起和主窗口状态保存。
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use tauri::{AppHandle, Manager, PhysicalSize, WebviewWindow, WindowEvent};
use tauri_plugin_window_state::{AppHandleExt, StateFlags};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetGUIThreadInfo, GetWindowPlacement, GUITHREADINFO, GUI_INMOVESIZE, WINDOWPLACEMENT,
};

const SAVE_TIMEOUT: Duration = Duration::from_secs(2);

pub(super) fn activate(window: &WebviewWindow) {
    // 让状态查询和操作在同一个 UI 线程任务里执行，避免连续唤起时使用过期状态。
    let app = window.app_handle().clone();
    if let Err(error) = window.run_on_main_thread(move || {
        if let Some(main) = app.get_webview_window("main") {
            bring_to_front(&main);
        }
    }) {
        tracing::warn!(window_label = window.label(), %error, "[window] activation dispatch failed");
    }
}

fn bring_to_front(window: &WebviewWindow) {
    let minimized = check("is_minimized", window.is_minimized());
    let visible = check("is_visible", window.is_visible());
    let size = window.inner_size().ok();
    tracing::info!(
        window_label = window.label(),
        minimized,
        visible,
        maximized = window.is_maximized().ok(),
        width = size.map(|s| s.width),
        height = size.map(|s| s.height),
        "[window] activating workspace"
    );

    // 已显示的窗口只聚焦。查询失败时保留原来的唤起路径，避免窗口留在托盘。
    if minimized.unwrap_or(true) {
        let _ = check("unminimize", window.unminimize());
    }
    if !visible.unwrap_or(false) {
        let _ = check("show", window.show());
    }
    let _ = check("focus", window.set_focus());
}

fn check<T>(operation: &str, result: tauri::Result<T>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            tracing::warn!(operation, %error, "[window] main workspace activation failed");
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Normal,
    Maximized,
    Minimized,
    Fullscreen,
}

fn current_mode(main: &WebviewWindow) -> tauri::Result<Mode> {
    if main.is_fullscreen()? {
        Ok(Mode::Fullscreen)
    } else if main.is_minimized()? {
        Ok(Mode::Minimized)
    } else if main.is_maximized()? {
        Ok(Mode::Maximized)
    } else {
        Ok(Mode::Normal)
    }
}

#[derive(Default)]
struct SizeHistory {
    reference: Cell<Option<(Mode, PhysicalSize<u32>)>>,
    restore_size: Cell<Option<PhysicalSize<u32>>>,
    last_maximized: Cell<Option<bool>>,
    revision: Arc<AtomicU64>,
}

pub(super) fn observe_size(window: &WebviewWindow) {
    let main = window.clone();
    let history = SizeHistory::default();
    if let Ok(size) = window.inner_size() {
        history.observe(window, size);
    }
    window.on_window_event(move |event| history.on_event(&main, event));
}

impl SizeHistory {
    fn on_event(&self, main: &WebviewWindow, event: &WindowEvent) {
        // 移动、再次调整尺寸或显示器缩放变化后，上一轮还原请求即失效。
        match event {
            WindowEvent::Resized(size) => {
                self.revision.fetch_add(1, Ordering::Relaxed);
                self.observe(main, *size);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.revision.fetch_add(1, Ordering::Relaxed);
                self.restore_size.set(None);
                tracing::info!(scale_factor, "[window] main workspace scale changed");
            }
            WindowEvent::Moved(_) | WindowEvent::Destroyed | WindowEvent::CloseRequested { .. } => {
                self.revision.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }
    }

    fn observe(&self, main: &WebviewWindow, size: PhysicalSize<u32>) {
        let Ok(mode) = current_mode(main) else { return };
        if area(size) == 0 && mode != Mode::Minimized {
            return;
        }
        let before = self.reference.get();
        // 以最近的最大面积为参照，连续缩小到一半时也能记录，拖动时不逐帧写日志。
        let significant = before.is_none_or(|(old_mode, old_size)| {
            old_mode != mode || (area(old_size) > 0 && area(size) <= area(old_size) / 2)
        });
        if significant || before.is_some_and(|(_, old_size)| area(size) > area(old_size)) {
            self.reference.set(Some((mode, size)));
        }
        if !significant {
            return;
        }
        let previous = before.map(|(mode, _)| mode);
        let interaction = foreground_state(main);
        tracing::info!(
            ?previous,
            ?mode,
            ?interaction,
            reference_width = before.map(|(_, size)| size.width),
            reference_height = before.map(|(_, size)| size.height),
            width = size.width,
            height = size.height,
            scale_factor = main.scale_factor().ok(),
            "[window] main workspace size changed"
        );
        if interaction == Some(Interaction::MovingOrSizing) {
            self.restore_size.set(None);
        }
        if previous != Some(mode) && !crate::desktop_shutdown::is_quitting() {
            self.change_mode(main, previous, mode);
        }
    }

    fn change_mode(&self, main: &WebviewWindow, previous: Option<Mode>, mode: Mode) {
        let expected = self.restore_size.take();
        if mode == Mode::Minimized && previous == Some(Mode::Maximized) {
            self.restore_size.set(normal_outer_size(main));
        }
        if !matches!(mode, Mode::Normal | Mode::Maximized) {
            return;
        }
        let maximized = mode == Mode::Maximized;
        let Some(was_maximized) = self.last_maximized.replace(Some(maximized)) else {
            return;
        };
        if was_maximized != maximized {
            save_maximized(main);
        }
        if let (Mode::Normal, Some(expected)) = (mode, expected) {
            defer_restore(main.app_handle(), self.revision.clone(), expected);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Interaction {
    Background,
    MovingOrSizing,
    Active,
}

fn foreground_state(main: &WebviewWindow) -> Option<Interaction> {
    let hwnd = main.hwnd().ok()?.0;
    // 只读取前台线程的活动窗口和移动状态，不记录句柄或其他程序的信息。
    let mut info: GUITHREADINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
    if unsafe { GetGUIThreadInfo(0, &mut info) } == 0 {
        return None;
    }
    Some(if info.hwndActive != hwnd {
        Interaction::Background
    } else if info.flags & GUI_INMOVESIZE != 0 {
        Interaction::MovingOrSizing
    } else {
        Interaction::Active
    })
}

fn normal_outer_size(main: &WebviewWindow) -> Option<PhysicalSize<u32>> {
    let hwnd = main.hwnd().ok()?.0;
    // 最小化时只读取系统预留的普通窗口外框，不能使用当前客户区的零尺寸。
    let mut placement: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
    placement.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
    if unsafe { GetWindowPlacement(hwnd, &mut placement) } == 0 {
        return None;
    }
    let rect = placement.rcNormalPosition;
    let width = u32::try_from(rect.right.checked_sub(rect.left)?).ok()?;
    let height = u32::try_from(rect.bottom.checked_sub(rect.top)?).ok()?;
    (width > 0 && height > 0).then_some(PhysicalSize::new(width, height))
}

fn defer_restore(app: &AppHandle, revision: Arc<AtomicU64>, expected: PhysicalSize<u32>) {
    // 任务栏和应用唤起共用同一次还原判断。先退出 WM_SIZE 回调再回到 UI 线程，避免重入。
    let current = revision.load(Ordering::Relaxed);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let handle = app.clone();
        if let Err(error) = app.run_on_main_thread(move || {
            if revision.load(Ordering::Relaxed) == current {
                finish_restore(&handle, expected);
            }
        }) {
            tracing::warn!(%error, "[window] restore dispatch failed");
        }
    });
}

fn finish_restore(app: &AppHandle, expected: PhysicalSize<u32>) {
    let Some(main) = app.get_webview_window("main") else {
        return;
    };
    if crate::desktop_shutdown::is_quitting() || !matches!(current_mode(&main), Ok(Mode::Normal)) {
        return;
    }
    let interaction = foreground_state(&main);
    let matches_normal = main.outer_size().ok() == Some(expected);
    let restore = matches_normal
        && interaction == Some(Interaction::Active)
        && matches!(main.is_visible(), Ok(true));
    tracing::info!(
        restore,
        matches_normal,
        ?interaction,
        "[window] checked restore after minimize"
    );
    if restore {
        let _ = check("maximize", main.maximize());
    }
}

fn save_maximized(main: &WebviewWindow) {
    // 插件的 Resized 监听只更新宽高。只在最大化切换时同步标记，供最小化期间更新使用。
    if let Err(error) = main.app_handle().save_window_state(StateFlags::MAXIMIZED) {
        tracing::warn!(%error, "[window] could not save maximized state");
    }
}

fn area(size: PhysicalSize<u32>) -> u64 {
    u64::from(size.width) * u64::from(size.height)
}

/// 安装器接手后进程直接退出，无法依赖窗口状态插件的 RunEvent::Exit。
pub(crate) fn save_before_update(app: &AppHandle) {
    // 插件持有缓存锁时会查询窗口，放在 UI 线程执行以免与尺寸事件互相等待。
    let (done, saved) = mpsc::sync_channel(1);
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        if let Err(error) = save_placement(&handle) {
            tracing::warn!(%error, "[window] pre-update window save failed");
        }
        let _ = done.send(());
    }) {
        tracing::warn!(%error, "[window] could not dispatch pre-update window save");
        return;
    }
    if let Err(error) = saved.recv_timeout(SAVE_TIMEOUT) {
        tracing::warn!(%error, "[window] pre-update window save unavailable");
    }
}

fn save_placement(app: &AppHandle) -> tauri_plugin_window_state::Result<()> {
    let Some(main) = app.get_webview_window("main") else {
        return Ok(());
    };
    // 最小化时 Windows 会暂时清除最大化标志，保留插件上次的有效状态。
    let minimized = main.is_minimized()?;
    let mut flags = StateFlags::POSITION | StateFlags::SIZE | StateFlags::FULLSCREEN;
    if !minimized {
        flags |= StateFlags::MAXIMIZED;
    }
    app.save_window_state(flags)?;
    tracing::info!(minimized, "[window] saved window state before update");
    Ok(())
}
