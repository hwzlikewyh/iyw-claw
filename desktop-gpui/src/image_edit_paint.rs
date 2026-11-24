use super::{
    model::{handles, Editor, Shape, Tool},
    paths::Segment,
};
use gpui_kit::*;

pub struct Viewport {
    pub bounds: Bounds<Pixels>,
    pub scale: f32,
}

impl Viewport {
    pub fn at(&self, point: Point<f32>) -> Point<Pixels> {
        self.bounds.origin + point.map(|v| px(v * self.scale))
    }
    pub fn rect(&self, bounds: Bounds<f32>) -> Bounds<Pixels> {
        Bounds::new(
            self.at(bounds.origin),
            bounds.size.map(|v| px(v * self.scale)),
        )
    }
}

pub struct Drawing {
    state: super::model::Snapshot,
    draft: Option<Shape>,
    tool: Tool,
    selected: Option<usize>,
}
impl From<&Editor> for Drawing {
    fn from(editor: &Editor) -> Self {
        Self {
            state: editor.state.clone(),
            draft: editor.draft.clone(),
            tool: editor.tool,
            selected: editor.selected,
        }
    }
}

pub fn paint(editor: &Drawing, area: &Viewport, w: &mut Window, cx: &mut App) {
    for (index, shape) in editor.state.shapes.iter().enumerate() {
        let chosen = editor.selected == Some(index) && editor.tool == Tool::Select;
        draw(shape, area, w, cx);
        if chosen {
            selection(area.rect(shape.bounds), 0x3b82f6, w);
        }
    }
    if let Some(shape) = &editor.draft {
        draw(shape, area, w, cx);
    }
    if let Some(crop) = editor.state.crop {
        let outer = area.bounds;
        let inner = area.rect(crop);
        for b in [
            Bounds::from_corners(outer.origin, point(outer.right(), inner.top())),
            Bounds::from_corners(point(outer.left(), inner.bottom()), outer.bottom_right()),
            Bounds::from_corners(point(outer.left(), inner.top()), inner.bottom_left()),
            Bounds::from_corners(inner.top_right(), point(outer.right(), inner.bottom())),
        ] {
            w.paint_quad(fill(b, black().opacity(0.48)));
        }
        w.paint_quad(fill(inner, Hsla::from(rgb(0x10b981)).opacity(0.06)));
        w.paint_quad(outline(inner, rgb(0x10b981), BorderStyle::Solid));
        if editor.tool == Tool::Crop {
            selection(inner, 0x10b981, w);
        }
    }
}

fn selection(bounds: Bounds<Pixels>, color: u32, w: &mut Window) {
    let blue = rgb(color);
    w.paint_quad(outline(bounds, blue, BorderStyle::Solid));
    for p in handles(Bounds::new(
        bounds.origin.map(f32::from),
        bounds.size.map(f32::from),
    )) {
        let point = point(px(p.x), px(p.y));
        let handle = Bounds::centered_at(point, size(px(9.), px(9.)));
        w.paint_quad(fill(handle, blue));
        w.paint_quad(outline(handle, white(), BorderStyle::Solid));
    }
}

fn draw(shape: &Shape, area: &Viewport, w: &mut Window, cx: &mut App) {
    if shape.tool == Tool::Text {
        draw_text(shape, area, w, cx);
        return;
    }
    let mut stroke = PathBuilder::stroke(px(shape.width * area.scale));
    if let PathStyle::Stroke(options) = &mut stroke.style {
        options.line_cap = LineCap::Round;
        options.line_join = LineJoin::Round;
    }
    path(&mut stroke, shape.outline(), area);
    if let Ok(path) = stroke.build() {
        w.paint_path(path, rgb(shape.color));
    }
    let head = shape.arrowhead();
    if !head.is_empty() {
        let mut fill = PathBuilder::fill();
        path(&mut fill, head, area);
        if let Ok(path) = fill.build() {
            w.paint_path(path, rgb(shape.color));
        }
    }
}

fn path(builder: &mut PathBuilder, segments: Vec<Segment>, area: &Viewport) {
    for segment in segments {
        match segment {
            Segment::Move(p) => builder.move_to(area.at(p)),
            Segment::Line(p) => builder.line_to(area.at(p)),
            Segment::Curve(a, b, p) => builder.cubic_bezier_to(area.at(p), area.at(a), area.at(b)),
            Segment::Quad(control, p) => builder.curve_to(area.at(p), area.at(control)),
            Segment::Close => builder.close(),
        }
    }
}

fn draw_text(shape: &Shape, area: &Viewport, w: &mut Window, cx: &mut App) {
    let height = shape.bounds.size.height / shape.text.lines().count().max(1) as f32;
    let font_size = height / 1.2 * area.scale;
    for (index, line) in shape.text.lines().enumerate() {
        let mut font = crate::dialog_controls::font();
        font.weight = FontWeight::BOLD;
        let run = TextRun {
            len: line.len(),
            font,
            color: rgb(shape.color).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped =
            w.text_system()
                .shape_line(line.to_owned().into(), px(font_size), &[run], None);
        let origin = area.at(shape.bounds.origin + point(2., index as f32 * height));
        let _ = shaped.paint(
            origin,
            px(height * area.scale),
            TextAlign::Left,
            None,
            w,
            cx,
        );
    }
}
