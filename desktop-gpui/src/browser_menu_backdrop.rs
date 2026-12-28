use super::*;

#[cfg(windows)]
const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
#[cfg(windows)]
const MENU_CAPTURE: &str = r#"{"format":"png"}"#;
#[cfg(windows)]
const CAPTURE_DEADLINE: Duration = Duration::from_millis(160);

#[derive(Default)]
pub(super) struct Backdrop {
    image: Option<Arc<RenderImage>>,
    tab: Option<String>,
    task: Option<Task<()>>,
    deadline: Option<Task<()>>,
}

impl Backdrop {
    pub(super) fn clear(&mut self, cx: &mut App) {
        self.task = None;
        self.deadline = None;
        self.tab = None;
        if let Some(image) = self.image.take() {
            cx.drop_image(image, None);
        }
    }
}

impl Browser {
    // Windows 子窗口会盖住 GPUI 弹层。只在菜单打开期间保留一帧，关闭或换页立即释放。
    #[cfg(not(windows))]
    pub(super) fn update_backdrop(&mut self, cx: &mut Context<Self>) {
        self.tools.backdrop.clear(cx);
    }

    #[cfg(windows)]
    pub(super) fn update_backdrop(&mut self, cx: &mut Context<Self>) {
        self.tools.backdrop.clear(cx);
        if self.state.full || !self.visible || !(self.tools.menu || self.tools.downloads) {
            return;
        }
        let Some(id) = self.state.active.clone() else {
            return;
        };
        let Some(page) = self.pages.get(&id) else {
            return;
        };
        let (tx, rx) = async_channel::bounded(1);
        let capture = page.read(cx).raw().call_devtools_protocol(
            "Page.captureScreenshot",
            MENU_CAPTURE,
            move |value| {
                let _ = tx.try_send(value);
            },
        );
        if capture.is_err() {
            return;
        }
        let renderer = cx.svg_renderer().clone();
        self.tools.backdrop.tab = Some(id.clone());
        self.tools.backdrop.deadline = Some(cx.spawn(async move |owner, cx| {
            cx.background_executor().timer(CAPTURE_DEADLINE).await;
            let _ = owner.update(cx, |b, cx| b.show_active(false, cx));
        }));
        self.tools.backdrop.task = Some(cx.spawn(async move |owner, cx| {
            let Ok(Some(data)) = rx.recv().await else {
                return;
            };
            let image = cx
                .background_executor()
                .spawn(async move { decode(data, renderer) })
                .await;
            let _ = owner.update(cx, |b, cx| {
                if b.state.active.as_ref() == Some(&id)
                    && b.tools.backdrop.tab.as_ref() == Some(&id)
                {
                    b.tools.backdrop.deadline = None;
                    b.tools.backdrop.image = image;
                    b.show_active(false, cx);
                    cx.notify();
                }
            });
        }));
    }

    pub(super) fn menu_capture_pending(&self) -> bool {
        self.tools.backdrop.deadline.is_some()
    }

    pub(in crate::browser_panel) fn menu_backdrop(&self) -> Option<AnyElement> {
        let frame = &self.tools.backdrop;
        if frame.tab != self.state.active {
            return None;
        }
        let image = frame.image.clone()?;
        Some(
            canvas(
                |_, _, _| (),
                move |bounds, _, w, _| {
                    let _ = w.paint_image(bounds, bounds, Corners::all(px(0.)), image, 0, false);
                },
            )
            .size_full()
            .into_any_element(),
        )
    }
}

#[cfg(windows)]
fn decode(data: String, renderer: SvgRenderer) -> Option<Arc<RenderImage>> {
    if data.len() > MAX_IMAGE_BYTES {
        return None;
    }
    let value: Value = serde_json::from_str(&data).ok()?;
    let bytes = crate::account_data::decode_image(value["data"].as_str()?).ok()?;
    Image::from_bytes(ImageFormat::Png, bytes)
        .to_image_data(renderer)
        .ok()
}
