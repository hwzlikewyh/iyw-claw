use gpui_kit::{size, DevicePixels, Image, ImageFormat, RenderImage, SvgRenderer, SvgSize};
use std::sync::Arc;

pub(crate) fn render(
    content: &str,
    renderer: SvgRenderer,
    side: i32,
) -> Result<Arc<RenderImage>, String> {
    if let Some((mime, data)) = content
        .strip_prefix("data:image/")
        .and_then(|s| s.split_once(";base64,"))
    {
        let bytes = crate::account_data::decode_image(data)?;
        let image = if mime == "svg+xml" {
            Arc::new(Image::from_bytes(ImageFormat::Svg, bytes))
        } else {
            crate::account_data::raster_image(bytes).ok_or("授权二维码格式无法识别")?
        };
        return image
            .to_image_data(renderer)
            .map_err(|_| "授权二维码无法解码".into());
    }
    let source = svg(content)?;
    let parsed = renderer
        .parse_svg(source.as_bytes())
        .map_err(|_| "授权二维码无法绘制")?;
    renderer
        .render_parsed(
            &parsed,
            SvgSize::ExactSize(size(DevicePixels(side), DevicePixels(side))),
        )
        .map_err(|_| "授权二维码无法绘制".into())
}
fn svg(content: &str) -> Result<String, String> {
    use qrcode::{Color, EcLevel, QrCode};
    let code = QrCode::with_error_correction_level(content.as_bytes(), EcLevel::L)
        .map_err(|_| "授权二维码内容无法编码")?;
    let width = code.width();
    let mut path = String::new();
    for y in 0..width {
        for x in 0..width {
            if code[(x, y)] == Color::Dark {
                path.push_str(&format!("M{x} {y}h1v1h-1z"));
            }
        }
    }
    Ok(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {width}" shape-rendering="crispEdges"><rect width="{width}" height="{width}" fill="white"/><path d="{path}" fill="black"/></svg>"#
    ))
}
