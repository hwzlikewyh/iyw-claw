use super::LoadedPicture;
use gpui_kit::*;
use std::path::Path;

pub(super) fn save(
    input: (LoadedPicture, String, i32),
    complete: impl FnOnce(Option<String>, &mut App) + 'static,
    cx: &mut App,
) {
    let (picture, name, rotation) = input;
    let mut name = name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
    if rotation != 0 {
        name = format!(
            "{}.png",
            Path::new(&name)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
        );
    }
    let choice = cx.prompt_for_new_path(Path::new("."), Some(&name));
    cx.spawn(async move |cx| {
        let result = match choice.await {
            Ok(Ok(Some(path))) => {
                cx.background_executor()
                    .spawn(async move {
                        let bytes = export(&picture, rotation)?;
                        write_image(&path, &bytes)
                    })
                    .await
            }
            Ok(Ok(None)) => Ok(()),
            Ok(Err(error)) => Err(error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        let _ = cx.update(|cx| complete(result.err(), cx));
    })
    .detach();
}

fn export(picture: &LoadedPicture, rotation: i32) -> Result<Vec<u8>, String> {
    if rotation == 0 {
        return Ok(picture.original.bytes.clone());
    }
    #[cfg(windows)]
    {
        let size = picture.render.size(0);
        let mut pixels = picture
            .render
            .as_bytes(0)
            .ok_or("图片没有可导出的内容")?
            .to_vec();
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let pixels = image::RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, pixels)
            .ok_or("图片尺寸无效")?;
        let image = image::DynamicImage::ImageRgba8(pixels);
        let rotated = match rotation.rem_euclid(360) {
            90 => image.rotate90(),
            180 => image.rotate180(),
            270 => image.rotate270(),
            _ => image,
        };
        let mut output = std::io::Cursor::new(Vec::new());
        rotated
            .write_to(&mut output, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(output.into_inner())
    }
    #[cfg(not(windows))]
    {
        Err("当前平台暂不支持导出旋转后的图片".into())
    }
}

pub(super) fn rotate(
    original: std::sync::Arc<RenderImage>,
    angle: i32,
) -> Result<std::sync::Arc<RenderImage>, String> {
    if angle == 0 {
        return Ok(original);
    }
    #[cfg(windows)]
    {
        let mut frames = Vec::new();
        for index in 0..original.frame_count() {
            let size = original.size(index);
            let data = original.as_bytes(index).ok_or("图片内容无法读取")?.to_vec();
            let source =
                image::RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, data)
                    .ok_or("图片尺寸无效")?;
            let rotated = match angle {
                90 => image::imageops::rotate90(&source),
                180 => image::imageops::rotate180(&source),
                270 => image::imageops::rotate270(&source),
                _ => source,
            };
            frames.push(image::Frame::from_parts(
                rotated,
                0,
                0,
                original.delay(index),
            ));
        }
        Ok(std::sync::Arc::new(RenderImage::new(frames)))
    }
    #[cfg(not(windows))]
    {
        Err("当前平台暂不支持旋转图片".into())
    }
}

pub(crate) fn write_image(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let temporary = path.with_file_name(format!(".iyw-image-{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result.map_err(|e| format!("保存图片失败：{e}"))
}
