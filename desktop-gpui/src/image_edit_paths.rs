use super::model::{Shape, Tool};
use gpui_kit::{point, Point};

pub enum Segment {
    Move(Point<f32>),
    Line(Point<f32>),
    Curve(Point<f32>, Point<f32>, Point<f32>),
    Quad(Point<f32>, Point<f32>),
    Close,
}

impl Shape {
    pub fn outline(&self) -> Vec<Segment> {
        use Segment::*;
        let b = self.bounds;
        match self.tool {
            Tool::Rectangle => vec![
                Move(b.origin),
                Line(b.top_right()),
                Line(b.bottom_right()),
                Line(b.bottom_left()),
                Close,
            ],
            Tool::Ellipse => ellipse(b),
            Tool::Freehand if self.points.len() > 2 => smooth(&self.points),
            Tool::Arrow | Tool::Freehand => self
                .points
                .iter()
                .enumerate()
                .map(|(i, p)| if i == 0 { Move(*p) } else { Line(*p) })
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn arrowhead(&self) -> Vec<Segment> {
        use Segment::*;
        if self.tool != Tool::Arrow || self.points.len() < 2 {
            return Vec::new();
        }
        let a = self.points[0];
        let b = self.points[1];
        let distance = (b.x - a.x).hypot(b.y - a.y).max(1.);
        let direction = point((b.x - a.x) / distance, (b.y - a.y) / distance);
        let length = self.width * 4.;
        let half = self.width * 1.5;
        let end = point(b.x - direction.x * length, b.y - direction.y * length);
        vec![
            Move(b),
            Line(point(
                end.x - direction.y * half,
                end.y + direction.x * half,
            )),
            Line(point(
                end.x + direction.y * half,
                end.y - direction.x * half,
            )),
            Close,
        ]
    }
}

// 与原前端 Konva Line 的 tension=0.2 保持相同的相邻点权重。
fn smooth(points: &[Point<f32>]) -> Vec<Segment> {
    const TENSION: f32 = 0.2;
    let mut controls = Vec::new();
    for triple in points.windows(3) {
        let (a, b, c) = (triple[0], triple[1], triple[2]);
        let first = (b.x - a.x).hypot(b.y - a.y);
        let second = (c.x - b.x).hypot(c.y - b.y);
        let total = first + second;
        if total == 0. {
            continue;
        }
        let direction = c - a;
        controls.push((
            b - direction * (TENSION * first / total),
            b,
            b + direction * (TENSION * second / total),
        ));
    }
    let Some(first) = controls.first() else {
        return vec![Segment::Move(points[0])];
    };
    let mut path = vec![Segment::Move(points[0]), Segment::Quad(first.0, first.1)];
    for pair in controls.windows(2) {
        path.push(Segment::Curve(pair[0].2, pair[1].0, pair[1].1));
    }
    if let Some(last) = controls.last() {
        path.push(Segment::Quad(last.2, *points.last().unwrap()));
    }
    path
}
fn ellipse(b: gpui_kit::Bounds<f32>) -> Vec<Segment> {
    use Segment::*;
    let c = b.center();
    let x = b.size.width / 2.;
    let y = b.size.height / 2.;
    const BEZIER_CIRCLE: f32 = 0.5522848;
    let k = BEZIER_CIRCLE;
    vec![
        Move(point(c.x + x, c.y)),
        Curve(
            point(c.x + x, c.y + y * k),
            point(c.x + x * k, c.y + y),
            point(c.x, c.y + y),
        ),
        Curve(
            point(c.x - x * k, c.y + y),
            point(c.x - x, c.y + y * k),
            point(c.x - x, c.y),
        ),
        Curve(
            point(c.x - x, c.y - y * k),
            point(c.x - x * k, c.y - y),
            point(c.x, c.y - y),
        ),
        Curve(
            point(c.x + x * k, c.y - y),
            point(c.x + x, c.y - y * k),
            point(c.x + x, c.y),
        ),
        Close,
    ]
}
