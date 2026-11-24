use super::{
    model::{Snapshot, Tool},
    paths::Segment,
};
use crate::message_image::LoadedPicture;
use gpui_kit::*;
use std::sync::Arc;

pub fn render(
    picture: &LoadedPicture,
    input: (Snapshot, Size<f32>, i32),
    renderer: SvgRenderer,
) -> Result<LoadedPicture, String> {
    #[cfg(windows)]
    {
        let (snapshot, stage, angle) = input;
        let mut base = rgba(&picture.render)?;
        draw_annotations(&mut base, (&snapshot, stage), &renderer)?;
        base = crop_image(base, snapshot.crop, stage);
        base = match angle.rem_euclid(360) {
            90 => image::imageops::rotate90(&base),
            180 => image::imageops::rotate180(&base),
            270 => image::imageops::rotate270(&base),
            _ => base,
        };
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(base)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        let original = Arc::new(Image::from_bytes(ImageFormat::Png, bytes.into_inner()));
        let render = original
            .to_image_data(renderer)
            .map_err(|e| e.to_string())?;
        Ok(LoadedPicture { original, render })
    }
    #[cfg(not(windows))]
    {
        let _ = (picture, input, renderer);
        Err("当前平台暂不支持导出图片编辑".into())
    }
}

#[cfg(windows)]
fn draw_annotations(
    base: &mut image::RgbaImage,
    (snapshot, stage): (&Snapshot, Size<f32>),
    renderer: &SvgRenderer,
) -> Result<(), String> {
    let (width, height) = base.dimensions();
    if !snapshot.shapes.is_empty() {
        let svg = document(&snapshot, stage, size(width, height));
        let parsed = renderer
            .parse_svg(svg.as_bytes())
            .map_err(|e| e.to_string())?;
        let overlay = renderer
            .render_parsed(
                &parsed,
                SvgSize::ExactSize(size(
                    DevicePixels(width as i32),
                    DevicePixels(height as i32),
                )),
            )
            .map_err(|e| e.to_string())?;
        image::imageops::overlay(base, &rgba(&overlay)?, 0, 0);
    }
    Ok(())
}

#[cfg(windows)]
fn crop_image(
    mut base: image::RgbaImage,
    crop: Option<Bounds<f32>>,
    stage: Size<f32>,
) -> image::RgbaImage {
    let (width, height) = base.dimensions();
    if let Some(crop) = crop {
        let factor = width as f32 / stage.width;
        let x = (crop.left() * factor).round().max(0.) as u32;
        let y = (crop.top() * factor).round().max(0.) as u32;
        let cw = (crop.size.width * factor).round().max(1.) as u32;
        let ch = (crop.size.height * factor).round().max(1.) as u32;
        base = image::imageops::crop_imm(
            &base,
            x.min(width - 1),
            y.min(height - 1),
            cw.min(width - x.min(width - 1)),
            ch.min(height - y.min(height - 1)),
        )
        .to_image();
    }
    base
}

#[cfg(windows)]
fn rgba(render: &RenderImage) -> Result<image::RgbaImage, String> {
    let size = render.size(0);
    let mut bytes = render.as_bytes(0).ok_or("图片内容为空")?.to_vec();
    for p in bytes.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    image::RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, bytes)
        .ok_or_else(|| "图片尺寸无效".into())
}

fn document(state: &Snapshot, stage: Size<f32>, output: Size<u32>) -> String {
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"#,
        output.width, output.height, stage.width, stage.height
    );
    for shape in &state.shapes {
        if shape.tool == Tool::Text {
            let height = shape.bounds.size.height / shape.text.lines().count().max(1) as f32;
            for (index, line) in shape.text.lines().enumerate() {
                svg.push_str(&format!(r##"<text x="{}" y="{}" fill="#{:06x}" font-family="Inter,Noto Sans SC,sans-serif" font-weight="bold" font-size="{}">{}</text>"##,
                    shape.bounds.left()+2.,shape.bounds.top()+(index as f32+0.85)*height,shape.color,height/1.2,escape(line)));
            }
        } else {
            svg.push_str(&format!(r##"<path d="{}" fill="none" stroke="#{:06x}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round"/>"##, path(shape.outline()),shape.color,shape.width));
            let head = shape.arrowhead();
            if !head.is_empty() {
                svg.push_str(&format!(
                    r##"<path d="{}" fill="#{:06x}"/>"##,
                    path(head),
                    shape.color
                ));
            }
        }
    }
    svg.push_str("</svg>");
    svg
}

fn path(segments: Vec<Segment>) -> String {
    segments
        .into_iter()
        .map(|s| match s {
            Segment::Move(p) => format!("M{} {}", p.x, p.y),
            Segment::Line(p) => format!("L{} {}", p.x, p.y),
            Segment::Curve(a, b, p) => format!("C{} {} {} {} {} {}", a.x, a.y, b.x, b.y, p.x, p.y),
            Segment::Quad(control, p) => format!("Q{} {} {} {}", control.x, control.y, p.x, p.y),
            Segment::Close => "Z".into(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
