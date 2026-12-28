use super::*;
use image::ImageDecoder;

const WIDTH_STEP: u32 = 64;
const MAX_RENDER_EDGE: u32 = 2048;
const DECODE_ALLOC: u64 = 96 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Thumbnails {
    ready: HashMap<u64, Thumbnail>,
    decoding: Option<Task<()>>,
}

struct Thumbnail {
    width: u32,
    image: Option<Arc<RenderImage>>,
}

impl Thumbnails {
    pub(super) fn image(&self, id: u64) -> Option<&Option<Arc<RenderImage>>> {
        self.ready.get(&id).map(|item| &item.image)
    }

    pub(super) fn clear(&mut self, cx: &mut App) {
        self.decoding = None;
        for (_, item) in self.ready.drain() {
            if let Some(image) = item.image {
                cx.drop_image(image, None);
            }
        }
    }

    fn keep(&mut self, visible: &[u64], cx: &mut App) {
        self.ready.retain(|key, item| {
            if visible.contains(key) {
                return true;
            }
            if let Some(image) = item.image.take() {
                cx.drop_image(image, None);
            }
            false
        });
    }

    fn decode(
        &mut self,
        (source, width): (Arc<Image>, u32),
        generation: u64,
        cx: &mut Context<HtmlDocument>,
    ) {
        let id = source.id();
        self.decoding = Some(cx.spawn(async move |owner, cx| {
            let image = cx
                .background_executor()
                .spawn(async move { thumbnail(source.bytes(), width) })
                .await;
            let _ = owner.update(cx, |doc, cx| {
                if doc.generation != generation || !doc.shown() {
                    return;
                }
                let Some(reader) = doc.reading.as_mut() else {
                    return;
                };
                let cache = &mut reader.thumbnails;
                cache.decoding = None;
                let old = cache.ready.insert(id, Thumbnail { width, image });
                if let Some(image) = old.and_then(|item| item.image) {
                    cx.drop_image(image, None);
                }
                cx.notify();
            });
        }));
    }
}

fn thumbnail(bytes: &[u8], width: u32) -> Option<Arc<RenderImage>> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(DECODE_ALLOC);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok();
    let mut decoded = image::DynamicImage::from_decoder(decoder).ok()?;
    if let Some(orientation) = orientation {
        decoded.apply_orientation(orientation);
    }
    let mut pixels = if decoded.width() > width || decoded.height() > MAX_RENDER_EDGE {
        decoded.thumbnail(width, MAX_RENDER_EDGE).into_rgba8()
    } else {
        decoded.into_rgba8()
    };
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])))
}

impl Reading {
    // 列表只绘制可见行，离屏图片的解码结果和纹理在这里一起释放。
    pub(super) fn sync_pictures(&mut self, generation: u64, w: &Window, cx: &mut Context<HtmlDocument>) {
        let viewport = self.scroll.viewport_bounds();
        if self.picture_rows.is_empty() {
            return;
        }
        let first = self.scroll.logical_scroll_top().item_ix;
        let start = self.picture_rows.partition_point(|&i| i < first);
        let mut visible = Vec::new();
        let mut next = None;
        for &index in &self.picture_rows[start..] {
            let Some(area) = self.scroll.bounds_for_item(index) else {
                continue;
            };
            if area.top() >= viewport.bottom() {
                break;
            }
            if !viewport.intersects(&area) {
                continue;
            }
            let Part::Pictures(pictures) = &self.parts[index] else {
                continue;
            };
            let target = self.layout.target_width(pictures.len(), w);
            for picture in pictures {
                let id = picture.source.id();
                visible.push(id);
                let width = target.min(picture.width as u32);
                let cached = self.thumbnails.ready.get(&id);
                if next.is_none() && cached.is_none_or(|item| item.width < width) {
                    next = Some((picture.source.clone(), width));
                }
            }
        }
        self.thumbnails.keep(&visible, cx);
        if self.thumbnails.decoding.is_none() {
            if let Some(request) = next {
                self.thumbnails.decode(request, generation, cx);
            }
        }
    }
}

impl style::Layout {
    pub(super) fn target_width(&self, count: usize, w: &Window) -> u32 {
        let columns = self.gallery_columns(count);
        let width = self.content_width() * f32::from(w.rem_size()) * w.scale_factor() / columns as f32;
        let pixels = (width.ceil() as u32).clamp(1, MAX_RENDER_EDGE);
        (pixels.div_ceil(WIDTH_STEP) * WIDTH_STEP).min(MAX_RENDER_EDGE)
    }
}
