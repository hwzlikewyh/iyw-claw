use super::*;
use std::{io::Read, sync::Arc};

#[derive(Clone)]
pub(super) struct Screenshot {
    pub source: Arc<Image>,
    pub render: Arc<RenderImage>,
}
impl Report {
    pub(super) fn add_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if self.images.len() + paths.len() > MAX_IMAGES {
            self.error = Some(label(&["LogReport", "errors", "screenshots"]));
            cx.notify();
            return;
        }
        let renderer = cx.svg_renderer().clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    paths
                        .into_iter()
                        .map(|path| {
                            let format = match path
                                .extension()
                                .and_then(|p| p.to_str())
                                .unwrap_or_default()
                                .to_ascii_lowercase()
                                .as_str()
                            {
                                "png" => ImageFormat::Png,
                                "jpg" | "jpeg" => ImageFormat::Jpeg,
                                "webp" => ImageFormat::Webp,
                                _ => return Err("截图格式不支持".to_owned()),
                            };
                            let mut bytes = vec![];
                            std::fs::File::open(path)
                                .map_err(|e| e.to_string())?
                                .take(MAX_IMAGE_BYTES + 1)
                                .read_to_end(&mut bytes)
                                .map_err(|e| e.to_string())?;
                            decode(Image::from_bytes(format, bytes), renderer.clone())
                        })
                        .collect::<Result<Vec<_>, String>>()
                })
                .await;
            let _ = view.update(cx, |s, cx| s.add_images(result, cx));
        })
        .detach();
    }
    pub(super) fn paste_images(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) -> bool {
        if self.busy {
            return false;
        }
        let paths: Vec<_> = item
            .entries()
            .iter()
            .filter_map(|entry| {
                if let ClipboardEntry::ExternalPaths(paths) = entry {
                    Some(paths.paths())
                } else {
                    None
                }
            })
            .flatten()
            .cloned()
            .collect();
        if !paths.is_empty() {
            self.add_paths(paths, cx);
            return true;
        }
        let images: Vec<_> = item
            .entries()
            .iter()
            .filter_map(|entry| {
                if let ClipboardEntry::Image(image) = entry {
                    Some(image.clone())
                } else {
                    None
                }
            })
            .collect();
        if images.is_empty() {
            return false;
        }
        let renderer = cx.svg_renderer().clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    images
                        .into_iter()
                        .map(|image| decode(image, renderer.clone()))
                        .collect()
                })
                .await;
            let _ = view.update(cx, |s, cx| s.add_images(result, cx));
        })
        .detach();
        true
    }
    fn add_images(&mut self, result: Result<Vec<Screenshot>, String>, cx: &mut Context<Self>) {
        match result {
            Ok(images) => {
                let total = self
                    .images
                    .iter()
                    .chain(&images)
                    .map(|image| image.source.bytes().len() as u64)
                    .sum::<u64>();
                if self.busy
                    || self.images.len() + images.len() > MAX_IMAGES
                    || total > MAX_TOTAL_BYTES
                {
                    for image in images {
                        cx.drop_image(image.render, None);
                    }
                    self.error = Some(label(&["LogReport", "errors", "screenshots"]));
                } else {
                    self.images.extend(images);
                    self.error = None;
                }
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }
}
fn decode(image: Image, renderer: SvgRenderer) -> Result<Screenshot, String> {
    if !matches!(
        image.format(),
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Webp
    ) || image.bytes().is_empty()
        || image.bytes().len() as u64 > MAX_IMAGE_BYTES
    {
        return Err(label(&["LogReport", "errors", "screenshots"]));
    }
    let render = image
        .to_image_data(renderer)
        .map_err(|e| format!("无法预览截图：{e}"))?;
    Ok(Screenshot {
        source: Arc::new(image),
        render,
    })
}
