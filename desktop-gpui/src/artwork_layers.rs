use super::*;
use gpui_kit::component::Disableable;
use std::sync::Arc;

#[path = "artwork_canvas.rs"]
mod canvas;
#[path = "artwork_export.rs"]
mod export;
#[path = "artwork_layer_panel.rs"]
mod panel;
#[path = "psd_reader.rs"]
pub(crate) mod psd;
#[path = "artwork_layer_view.rs"]
mod view;

const MAX_LAYER_BYTES: usize = 32 * 1024 * 1024;
const MAX_PIXELS: u64 = 100_000_000;
const PREVIEW_EDGE: u32 = 1280;
const PREVIEW_PIXELS: usize = 8_000_000;

struct Layer {
    name: String,
    url: String,
    hidden: bool,
    opacity: u8,
    failed: bool,
    pixels: Option<Arc<RenderImage>>,
    size: Option<(u32, u32)>,
}

pub(super) struct Stack {
    api: Service,
    saved: Option<psd::Saved>,
    layers: Vec<Layer>,
    partial: bool,
    uncertain: bool,
    solo: Option<usize>,
    reverse: bool,
    open: bool,
    zoom: f32,
    viewport: canvas::Viewport,
    loading: Option<Task<()>>,
    export: Option<Task<()>>,
    notice: Option<String>,
    wide: bool,
}

impl Stack {
    pub(super) fn open(result: Arc<ResultView>, api: Service, cx: &mut App) -> Entity<Self> {
        let ResultView::Layers { urls, names, partial, uncertain } = result.as_ref() else { unreachable!() };
        let layers = urls
            .iter()
            .enumerate()
            .map(|(i, url)| Layer {
                name: names.get(i).filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| format!("图层 {}", i + 1)),
                url: url.clone(),
                hidden: false,
                opacity: u8::MAX,
                failed: false,
                pixels: None,
                size: None,
            })
            .collect();
        cx.new(|cx| {
            cx.on_release(|s: &mut Stack, cx| s.release(cx)).detach();
            let mut state = Self::new(api, layers);
            state.partial = *partial;
            state.uncertain = *uncertain;
            state.load(cx);
            state
        })
    }
    fn new(api: Service, layers: Vec<Layer>) -> Self {
        Self {
            saved: None,
            api,
            layers,
            partial: false,
            uncertain: false,
            solo: None,
            reverse: false,
            open: true,
            zoom: 1.,
            viewport: Default::default(),
            loading: None,
            export: None,
            notice: None,
            wide: false,
        }
    }
    fn changed(&self) -> bool {
        self.reverse
            || self.solo.is_some()
            || self.layers.iter().enumerate().any(|(i, l)| l.hidden != self.original_hidden(i))
    }
    fn original_hidden(&self, i: usize) -> bool {
        self.saved.as_ref().is_some_and(|s| s.hidden[i])
    }
    fn release(&mut self, cx: &mut App) {
        self.viewport.release(cx);
        if let Some(saved) = self.saved.take() {
            cx.drop_image(saved.pixels, None);
        }
        for layer in &mut self.layers {
            if let Some(image) = layer.pixels.take() {
                cx.drop_image(image, None);
            }
        }
    }
    fn load(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let count = self.layers.len();
        let urls: Vec<_> = self
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.pixels.is_none())
            .map(|(i, l)| (i, l.url.clone()))
            .collect();
        let side = PREVIEW_EDGE.min(((PREVIEW_PIXELS / count.max(1)) as f64).sqrt() as u32);
        self.loading = Some(cx.spawn(async move |view, cx| {
            for (i, url) in urls {
                let api = api.clone();
                let decoded = cx.background_executor().spawn(async move { thumbnail(&api, &url, side) }).await;
                if view
                    .update(cx, |s, cx| {
                        let layer = &mut s.layers[i];
                        layer.failed = decoded.is_err();
                        if let Ok((size, pixels)) = decoded {
                            layer.pixels = Some(pixels);
                            layer.size = Some(size);
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let _ = view.update(cx, |s, cx| {
                s.loading = None;
                if s.mismatch() {
                    s.solo = s.layers.iter().position(|l| l.size.is_some());
                }
                cx.notify();
            });
        }));
    }
    fn mismatch(&self) -> bool {
        let mut sizes = self.layers.iter().filter_map(|l| l.size);
        let first = sizes.next();
        sizes.any(|size| Some(size) != first)
    }
    fn order(&self) -> Vec<usize> {
        let mut indices: Vec<_> = (0..self.layers.len()).collect();
        if self.reverse {
            indices.reverse();
        }
        indices
    }
    fn shown(&self, i: usize) -> bool {
        let layer = &self.layers[i];
        if layer.failed {
            return false;
        }
        if let Some(solo) = self.solo {
            return i == solo;
        }
        if self.mismatch() {
            return self.layers.iter().position(|l| l.size.is_some()) == Some(i);
        }
        !layer.hidden
    }
    fn toggle(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.mismatch() {
            self.solo = Some(i);
        } else {
            self.solo = None;
            self.layers[i].hidden = !self.layers[i].hidden;
        }
        cx.notify();
    }
    fn reset(&mut self, cx: &mut Context<Self>) {
        self.reverse = false;
        self.solo = None;
        for i in 0..self.layers.len() {
            self.layers[i].hidden = self.original_hidden(i);
        }
        cx.notify();
    }
}

fn load_raster(api: &Service, url: &str) -> Result<(Vec<u8>, image::DynamicImage), String> {
    use image::ImageDecoder;
    let bytes = api.request_bytes("fetch_remote_image", json!({"url":url})).map_err(|_| "无法读取图层。")?;
    if bytes.len() > MAX_LAYER_BYTES {
        return Err(export::LIMIT.into());
    }
    let reader =
        image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().map_err(|_| "图片格式无效")?;
    if !matches!(reader.format(), Some(image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP)) {
        return Err("暂不支持该图层格式。".into());
    }
    let decoder = reader.into_decoder().map_err(|_| "图层解码失败。")?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(export::LIMIT.into());
    }
    let image = image::DynamicImage::from_decoder(decoder).map_err(|_| "图层解码失败。")?;
    Ok((bytes, image))
}

fn thumbnail(api: &Service, url: &str, side: u32) -> Result<((u32, u32), Arc<RenderImage>), String> {
    let (_, image) = load_raster(api, url)?;
    let size = (image.width(), image.height());
    let mut rgba =
        if size.0.max(size.1) > side { image.thumbnail(side, side).into_rgba8() } else { image.into_rgba8() };
    for pixel in rgba.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    let pixels = Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]));
    Ok::<_, String>((size, pixels))
}
