use gpui_kit::*;
use std::sync::Arc;

const LOGICAL_SIDE: f32 = 16.;
struct Logo {
    side: i32,
    image: Option<Arc<RenderImage>>,
}

pub(crate) fn render(w: &mut Window, cx: &mut App) -> AnyElement {
    #[cfg(target_os = "windows")]
    if crate::desktop_brand::custom_logo() {
        return img(crate::chrome::logo())
            .size(px(LOGICAL_SIDE))
            .into_any_element();
    }
    let side = (LOGICAL_SIDE * w.scale_factor()).round().max(1.) as i32;
    let state = w.use_keyed_state("brand-icon-raster", cx, |_, cx| {
        cx.on_release(|logo: &mut Logo, cx| {
            if let Some(image) = logo.image.take() {
                cx.drop_image(image, None);
            }
        })
        .detach();
        Logo {
            side,
            image: raster(side, cx),
        }
    });
    if state.read(cx).side != side {
        state.update(cx, |logo, cx| {
            if let Some(image) = logo.image.take() {
                cx.drop_image(image, None);
            }
            logo.side = side;
            logo.image = raster(side, cx);
        });
    }
    match &state.read(cx).image {
        Some(image) => img(image.clone()).size(px(LOGICAL_SIDE)).into_any_element(),
        None => img(crate::chrome::logo())
            .size(px(LOGICAL_SIDE))
            .into_any_element(),
    }
}

fn raster(side: i32, cx: &App) -> Option<Arc<RenderImage>> {
    // 直接按显示器物理像素栅格化矢量，避免先缩成 PNG 再由 GPU 二次缩放。
    let renderer = cx.svg_renderer();
    let svg = renderer
        .parse_svg(include_bytes!("../../public/icon.svg"))
        .ok()?;
    renderer
        .render_parsed(
            &svg,
            SvgSize::ExactSize(size(DevicePixels(side), DevicePixels(side))),
        )
        .ok()
}
