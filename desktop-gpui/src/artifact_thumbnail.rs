use gpui_kit::{assets::IconName, base::ElementExt, component::Icon, *};
use std::{
    io::{BufRead, Cursor, Seek},
    path::PathBuf,
    sync::Arc,
};

const MAX_PIXELS: u64 = 36 * 1024 * 1024;
const MAX_ALLOC: u64 = 192 * 1024 * 1024;
const THUMB_SIDE: u32 = 192;
const COVER_BOUNDS: (u32, u32) = (640, 360);
static DECODER: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

pub(crate) fn scaled(
    mut reader: image::ImageReader<impl BufRead + Seek>,
    (max_width, max_height): (u32, u32),
) -> Option<Arc<RenderImage>> {
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let decoder = reader.into_decoder().ok()?;
    let (width, height) = image::ImageDecoder::dimensions(&decoder);
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return None;
    }
    let decoded = image::DynamicImage::from_decoder(decoder).ok()?;
    let mut rgba = if width > max_width || height > max_height {
        decoded.thumbnail(max_width, max_height).into_rgba8()
    } else {
        decoded.into_rgba8()
    };
    for pixel in rgba.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(rgba)])))
}

enum Source {
    Local(PathBuf),
    Remote(crate::service::Service, String),
}

#[derive(Default)]
struct Thumbnail {
    seen: bool,
    image: Option<Arc<RenderImage>>,
    loading: Option<Task<()>>,
}

impl Thumbnail {
    fn clear(&mut self, cx: &mut App) {
        self.loading = None;
        self.seen = false;
        if let Some(image) = self.image.take() {
            cx.drop_image(image, None);
        }
    }

    fn load(&mut self, (source, size): (Source, (u32, u32)), cx: &mut Context<Self>) {
        if self.seen {
            return;
        }
        self.seen = true;
        self.loading = Some(cx.spawn(async move |view, cx| {
            let value = cx
                .background_executor()
                .spawn(async move {
                    let _permit = DECODER.acquire().await.ok()?;
                    match source {
                        Source::Local(path) => scaled(
                            image::ImageReader::open(path)
                                .ok()?
                                .with_guessed_format()
                                .ok()?,
                            size,
                        ),
                        Source::Remote(api, url) => {
                            let bytes = api
                                .request_bytes("fetch_remote_image", serde_json::json!({"url":url}))
                                .ok()?;
                            let reader = image::ImageReader::new(Cursor::new(bytes))
                                .with_guessed_format()
                                .ok()?;
                            scaled(reader, size)
                        }
                    }
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.loading = None;
                s.image = value;
                cx.notify();
            });
        }));
    }
}

pub(crate) fn tile(
    request: (SharedString, &str, Option<crate::service::Service>),
    w: &mut Window,
    cx: &mut App,
) -> AnyElement {
    element(request, (THUMB_SIDE, THUMB_SIDE), (w, cx))
}

pub(crate) fn cover(
    (key, path, api): (SharedString, &str, crate::service::Service),
    (w, cx): (&mut Window, &mut App),
    height: Pixels,
) -> AnyElement {
    let image = element((key, path, Some(api)), COVER_BOUNDS, (w, cx));
    div()
        .absolute()
        .inset_0()
        .size_full()
        .p_2()
        .overflow_hidden()
        .child(
            div()
                .h((height - px(16.)).max(px(1.)))
                .w_full()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .child(image),
        )
        .into_any_element()
}

pub(crate) fn scenario_cover(
    (name, small): (&'static str, bool),
    w: &mut Window,
    cx: &mut App,
) -> AnyElement {
    const ICON_BOUNDS: (u32, u32) = (48, 48);
    let key = SharedString::from(format!("case-cover:{small}:{name}"));
    let state = state_for(key, w, cx);
    if let Some(image) = state.read(cx).image.as_ref() {
        return img(image.clone()).size_full().object_fit(ObjectFit::Cover).into_any_element();
    }
    div().size_full().on_prepaint(move |bounds, w, cx| {
        if !w.is_visible() || state.read(cx).seen || !w.content_mask().bounds.intersects(&bounds) {
            return;
        }
        let Some(root) = std::env::var_os("IYW_CLAW_STATIC_DIR") else { return; };
        let file = PathBuf::from(root).join("scenario-cases").join(name);
        let size = if small { ICON_BOUNDS } else { COVER_BOUNDS };
        state.update(cx, |s, cx| s.load((Source::Local(file), size), cx));
    }).into_any_element()
}

fn state_for(key: SharedString, w: &mut Window, cx: &mut App) -> Entity<Thumbnail> {
    w.use_keyed_state(key, cx, |w, cx| {
        cx.observe_window_visibility(w, |s: &mut Thumbnail, visibility, _, cx| {
            if !visibility.is_visible() {
                s.clear(cx);
            }
            cx.notify();
        })
        .detach();
        cx.on_release(|s: &mut Thumbnail, cx| s.clear(cx)).detach();
        Thumbnail::default()
    })
}

fn element(
    (key, path, api): (SharedString, &str, Option<crate::service::Service>),
    size: (u32, u32),
    (w, cx): (&mut Window, &mut App),
) -> AnyElement {
    let state = state_for(key, w, cx);
    if let Some(image) = state.read(cx).image.as_ref() {
        return img(image.clone())
            .min_h_0()
            .min_w_0()
            .max_h_full()
            .max_w_full()
            .size_full()
            .object_fit(ObjectFit::Contain)
            .into_any_element();
    }
    let placeholder = div()
        .size_full()
        .flex()
        .justify_center()
        .items_center()
        .child(Icon::from(IconName::Image).size_6());
    if state.read(cx).seen {
        return placeholder.into_any_element();
    }
    let path = path.to_owned();
    placeholder
        .on_prepaint(move |bounds, w, cx| {
            if !w.is_visible()
                || state.read(cx).seen
                || !w.content_mask().bounds.intersects(&bounds)
            {
                return;
            }
            let source = match api {
                Some(api) => Source::Remote(api, path),
                None => Source::Local(PathBuf::from(path)),
            };
            state.update(cx, |s, cx| s.load((source, size), cx));
        })
        .into_any_element()
}
