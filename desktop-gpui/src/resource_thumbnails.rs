use super::*;
use gpui_kit::base::ElementExt;
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

// 卡片封面按两倍像素保留，只有显式打开图片时才加载原始分辨率。
const COVER_WIDTH: u32 = 640;
const COVER_HEIGHT: u32 = 360;
const MAX_PIXELS: u64 = 36 * 1024 * 1024;
const MAX_ALLOC: u64 = 192 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Covers {
    images: HashMap<i64, Option<Arc<RenderImage>>>,
    waiting: VecDeque<(i64, PathBuf)>,
    decoding: Option<(i64, Task<()>)>,
    revision: u64,
}

impl Covers {
    pub(super) fn clear(&mut self, cx: &mut App) {
        self.revision += 1;
        self.waiting.clear();
        self.decoding.take();
        for image in self.images.drain().filter_map(|(_, img)| img) {
            cx.drop_image(image, None);
        }
    }
}

fn decode(path: PathBuf) -> Option<Arc<RenderImage>> {
    let mut reader = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let decoder = reader.into_decoder().ok()?;
    let (width, height) = image::ImageDecoder::dimensions(&decoder);
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return None;
    }
    let decoded = image::DynamicImage::from_decoder(decoder).ok()?;
    let mut rgba = if width > COVER_WIDTH || height > COVER_HEIGHT {
        decoded.thumbnail(COVER_WIDTH, COVER_HEIGHT).into_rgba8()
    } else {
        decoded.into_rgba8()
    };
    for pixel in rgba.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(rgba)])))
}

impl Resources {
    pub(super) fn small_cover(&self, a: &crate::search::Artifact, cx: &Context<Self>) -> Option<AnyElement> {
        if a.kind != "file" {
            return None;
        }
        let path = PathBuf::from(&a.path);
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "bmp") {
            return None;
        }
        let id = a.id;
        if let Some(image) = self.covers.images.get(&id) {
            return image.as_ref().map(|small| {
                img(small.clone())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .into_any_element()
            });
        }
        let owner = cx.weak_entity();
        let stamp = self.covers.revision;
        let placeholder = div()
            .id(("resource-thumbnail", id as usize))
            .absolute()
            .inset_0()
            .size_full()
            .on_prepaint(move |bounds, w, cx| {
                if !w.is_visible() || !w.content_mask().bounds.intersects(&bounds) {
                    return;
                }
                let _ = owner.update(cx, |s, cx| {
                    if s.covers.revision == stamp {
                        s.queue_cover(id, &path, cx);
                    }
                });
            });
        Some(placeholder.into_any_element())
    }

    fn queue_cover(&mut self, id: i64, path: &PathBuf, cx: &mut Context<Self>) {
        if self.covers.images.contains_key(&id)
            || self.covers.decoding.as_ref().is_some_and(|(n, _)| *n == id)
            || self.covers.waiting.iter().any(|(n, _)| *n == id)
        {
            return;
        }
        self.covers.waiting.push_back((id, path.clone()));
        self.next_cover(cx);
    }

    fn next_cover(&mut self, cx: &mut Context<Self>) {
        if self.covers.decoding.is_some() {
            return;
        }
        let Some((id, path)) = self.covers.waiting.pop_front() else {
            return;
        };
        let stamp = self.covers.revision;
        let task = cx.spawn(async move |view, cx| {
            let image = cx.background_executor().spawn(async move { decode(path) }).await;
            let _ = view.update(cx, |s, cx| {
                if s.covers.revision != stamp {
                    return;
                }
                s.covers.decoding = None;
                s.covers.images.insert(id, image);
                s.next_cover(cx);
                cx.notify();
            });
        });
        self.covers.decoding = Some((id, task));
    }
}
