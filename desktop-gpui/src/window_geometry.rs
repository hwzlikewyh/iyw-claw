use gpui_kit::*;

const SCREEN_MARGIN: f32 = 16.;

/// 使用平台提供的可用区域，避开任务栏并沿用显示器的逻辑像素换算。
pub(crate) fn options(
    display: Option<DisplayId>,
    sizes: (Size<Pixels>, Size<Pixels>),
    cx: &App,
) -> WindowOptions {
    let (preferred, minimum) = sizes;
    let display = display
        .and_then(|id| cx.find_display(id))
        .or_else(|| cx.primary_display());
    let area = display
        .as_ref()
        .map(|d| d.visible_bounds())
        .unwrap_or(Bounds {
            origin: point(px(0.), px(0.)),
            size: preferred + size(px(SCREEN_MARGIN * 2.), px(SCREEN_MARGIN * 2.)),
        });
    let available = size(
        (area.size.width - px(SCREEN_MARGIN * 2.)).max(px(1.)),
        (area.size.height - px(SCREEN_MARGIN * 2.)).max(px(1.)),
    );
    let size = preferred.min(&available);
    let bounds = Bounds {
        origin: area.center() - (size / 2.).into(),
        size,
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(minimum.min(&available)),
        display_id: display.map(|d| d.id()),
        ..gpui_kit::component::TitleBar::window_options()
    }
}
/// 在 GPUI 完成异步开窗后，在应用线程处理窗口和视图。
pub(crate) fn open<V: gpui_kit::Render>(
    options: gpui_kit::WindowOptions,
    cx: &mut gpui_kit::App,
    build: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App) -> gpui_kit::Entity<V> + 'static,
    ready: impl FnOnce(Result<(gpui_kit::AnyWindowHandle, gpui_kit::Entity<V>), String>, &mut gpui_kit::App) + 'static,
) {
    let task = gpui_kit::open_window(options, cx, build);
    cx.spawn(async move |cx| {
        let result = task.await.map_err(|error| format!("{error:#}"));
        cx.update(|cx| ready(result, cx));
    }).detach();
}
