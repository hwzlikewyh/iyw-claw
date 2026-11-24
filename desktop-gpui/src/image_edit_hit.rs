use super::model::{Shape, Tool};
use gpui_kit::{point, Point};

impl Shape {
    pub fn contains(&self, at: Point<f32>) -> bool {
        let b = self.bounds;
        let pad = self.width.max(6.);
        if at.x < b.left() - pad
            || at.x > b.right() + pad
            || at.y < b.top() - pad
            || at.y > b.bottom() + pad
        {
            return false;
        }
        match self.tool {
            Tool::Rectangle => {
                (at.x - b.left())
                    .abs()
                    .min((at.x - b.right()).abs())
                    .min((at.y - b.top()).abs())
                    .min((at.y - b.bottom()).abs())
                    <= pad
            }
            Tool::Ellipse => {
                let c = b.center();
                let rx = (b.size.width / 2.).max(1.);
                let ry = (b.size.height / 2.).max(1.);
                let distance = ((at.x - c.x) / rx).hypot((at.y - c.y) / ry);
                (distance - 1.).abs() * rx.min(ry) <= pad
            }
            Tool::Arrow | Tool::Freehand => self
                .points
                .windows(2)
                .any(|p| line_distance(at, p[0], p[1]) <= pad),
            Tool::Text => true,
            _ => false,
        }
    }
}
fn line_distance(p: Point<f32>, a: Point<f32>, b: Point<f32>) -> f32 {
    let d = b - a;
    let length = d.x * d.x + d.y * d.y;
    let t = if length > 0. {
        ((p.x - a.x) * d.x + (p.y - a.y) * d.y) / length
    } else {
        0.
    }
    .clamp(0., 1.);
    let nearest = point(a.x + d.x * t, a.y + d.y * t);
    (p.x - nearest.x).hypot(p.y - nearest.y)
}
