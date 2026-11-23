use gpui_kit::{RenderImage, SvgRenderer};
use serde::Deserialize;
use std::{f64::consts::PI, sync::Arc};

pub const WIDTH: f32 = 320.;
pub const HEIGHT: f32 = 194.;
pub const MAX_POSITION: f32 = 260.;
pub const CROP_WIDTH: f32 = 63.;

#[derive(Deserialize)]
pub struct Puzzle {
    pub id: String,
    image_data: String,
    coords_x: f64,
    coords_y: f64,
}
pub struct Layers {
    pub background: Arc<RenderImage>,
    pub piece: Arc<RenderImage>,
}

fn arc(cx: f64, cy: f64, r: f64, from: f64, to: f64, ccw: bool) -> String {
    let point = |angle: f64| (cx + r * (angle * PI).cos(), cy + r * (angle * PI).sin());
    let (x1, y1) = point(from);
    let (x2, y2) = point(to);
    let sweep = if ccw {
        (from - to).rem_euclid(2.)
    } else {
        (to - from).rem_euclid(2.)
    };
    format!(
        "L{x1} {y1} A{r} {r} 0 {} {} {x2} {y2}",
        u8::from(sweep > 1.),
        u8::from(!ccw)
    )
}

impl Puzzle {
    pub fn render(self, renderer: SvgRenderer, scale: f32) -> Result<Layers, String> {
        let (x, y) = (self.coords_x, self.coords_y);
        let data = self.image_data;
        let (mime, encoded) = data.split_once(',').ok_or("图片数据无效")?;
        if !matches!(
            mime,
            "data:image/png;base64" | "data:image/jpeg;base64" | "data:image/webp;base64"
        ) || !encoded
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'='))
            || !x.is_finite()
            || !y.is_finite()
        {
            return Err("图片数据无效".into());
        }
        let right = x + 42.;
        let bottom = y + 42.;
        let top_arc = arc(x + 21., y - 7., 9., 0.72, 2.26, false);
        let right_arc = arc(right + 7., y + 21., 9., 1.21, 2.78, false);
        let left_arc = arc(x + 7., y + 21., 9.4, 2.76, 1.24, true);
        let path=format!("M{x} {y} {top_arc} L{right} {y} {right_arc} L{right} {bottom} L{x} {bottom} {left_arc} Z");
        let image = format!(
            r#"<image width="320" height="194" preserveAspectRatio="none" xlink:href="{data}"/>"#
        );
        let outline = format!(r#"<path d="{path}" fill="none" stroke="white" stroke-width="2"/>"#);
        let svg = |width, content: String| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{width}" height="194">{content}</svg>"#
            )
        };
        let background = svg(
            WIDTH,
            format!(
                r#"{image}<path d="{path}" fill="black" fill-opacity=".55"/><g opacity=".9">{outline}</g>"#
            ),
        );
        let piece = svg(
            CROP_WIDTH,
            format!(
                r#"<defs><clipPath id="piece"><path d="{path}"/></clipPath></defs><g transform="translate({} 0)"><g clip-path="url(#piece)">{image}</g>{outline}</g>"#,
                3. - x
            ),
        );
        let rasterize = |source: &str| {
            renderer
                .render_single_frame(source.as_bytes(), scale)
                .map_err(|_| "验证图片加载失败，请点击刷新重试".to_owned())
        };
        Ok(Layers {
            background: rasterize(&background)?,
            piece: rasterize(&piece)?,
        })
    }
}
