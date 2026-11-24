use gpui_kit::{point, size, Bounds, Point, Size};
use std::sync::Arc;

pub const COLORS: [u32; 5] = [0xef4444, 0xf59e0b, 0x22c55e, 0x3b82f6, 0xf8fafc];
pub const WIDTHS: [f32; 3] = [2., 4., 8.];
const HISTORY_LIMIT: usize = 50;
pub const TEXT_SIZE: f32 = 24.;
pub const MIN_DRAW_SIZE: f32 = 3.;

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Tool {
    #[default]
    Select,
    Crop,
    Rectangle,
    Ellipse,
    Arrow,
    Freehand,
    Text,
}

#[derive(Clone, PartialEq)]
pub struct Shape {
    pub tool: Tool,
    pub bounds: Bounds<f32>,
    pub points: Arc<[Point<f32>]>,
    pub text: String,
    pub color: u32,
    pub width: f32,
}

#[derive(Clone, Default, PartialEq)]
pub struct Snapshot {
    pub shapes: Vec<Shape>,
    pub crop: Option<Bounds<f32>>,
}

pub struct Editor {
    pub active: bool,
    pub tool: Tool,
    pub color: u32,
    pub width: f32,
    pub state: Snapshot,
    pub selected: Option<usize>,
    pub draft: Option<Shape>,
    pub size: Size<f32>,
    past: Vec<Snapshot>,
    future: Vec<Snapshot>,
}

impl Editor {
    pub fn new(width: f32, height: f32) -> Self {
        let scale = (1600. / width).min(1200. / height).min(1.);
        Self {
            active: false,
            tool: Tool::Select,
            color: COLORS[0],
            width: 4.,
            state: Snapshot::default(),
            selected: None,
            draft: None,
            size: size((width * scale).round(), (height * scale).round()),
            past: Vec::new(),
            future: Vec::new(),
        }
    }
    pub fn modified(&self) -> bool {
        !self.state.shapes.is_empty() || self.state.crop.is_some()
    }
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn commit(&mut self, next: Snapshot) {
        if self.state == next {
            return;
        }
        self.past.push(std::mem::replace(&mut self.state, next));
        if self.past.len() > HISTORY_LIMIT {
            self.past.remove(0);
        }
        self.future.clear();
    }

    pub fn undo(&mut self) {
        if let Some(previous) = self.past.pop() {
            self.future
                .push(std::mem::replace(&mut self.state, previous));
            self.selected = None;
        }
    }
    pub fn redo(&mut self) {
        if let Some(next) = self.future.pop() {
            self.past.push(std::mem::replace(&mut self.state, next));
            self.selected = None;
        }
    }
    pub fn remove_selected(&mut self) {
        if let Some(index) = self.selected.take() {
            let mut next = self.state.clone();
            if index < next.shapes.len() {
                next.shapes.remove(index);
                self.commit(next);
            }
        }
    }
    pub fn clear(&mut self) {
        self.commit(Snapshot::default());
        self.selected = None;
    }
    pub fn choose(&mut self, tool: Tool) {
        self.tool = tool;
        self.selected = None;
        self.draft = None;
        if tool == Tool::Crop && self.state.crop.is_none() {
            let mut next = self.state.clone();
            next.crop = Some(Bounds::new(
                point(self.size.width * 0.1, self.size.height * 0.1),
                size(self.size.width * 0.8, self.size.height * 0.8),
            ));
            self.commit(next);
        }
    }
    pub fn add(&mut self, shape: Shape) {
        let mut next = self.state.clone();
        next.shapes.push(shape);
        self.commit(next);
        self.selected = Some(self.state.shapes.len() - 1);
        self.draft = None;
    }
    pub fn shape(&self, at: Point<f32>) -> Shape {
        Shape {
            tool: self.tool,
            bounds: Bounds::new(at, size(0., 0.)),
            points: vec![at].into(),
            text: String::new(),
            color: self.color,
            width: self.width,
        }
    }
    pub fn hit(&self, at: Point<f32>) -> Option<usize> {
        self.state
            .shapes
            .iter()
            .rposition(|shape| shape.contains(at))
    }
}

impl Shape {
    pub fn update(&mut self, start: Point<f32>, end: Point<f32>) {
        self.bounds = between(start, end);
        match self.tool {
            Tool::Arrow => self.points = vec![start, end].into(),
            Tool::Freehand => {
                let mut points = self.points.to_vec();
                points.push(end);
                let mut min = points[0];
                let mut max = points[0];
                for p in &points {
                    min.x = min.x.min(p.x);
                    min.y = min.y.min(p.y);
                    max.x = max.x.max(p.x);
                    max.y = max.y.max(p.y);
                }
                self.bounds = between(min, max);
                self.points = points.into();
            }
            _ => {}
        }
    }
    pub fn transformed(&self, bounds: Bounds<f32>) -> Self {
        let mut shape = self.clone();
        let old = self.bounds;
        shape.points = self
            .points
            .iter()
            .map(|p| {
                point(
                    bounds.left() + (p.x - old.left()) * bounds.size.width / old.size.width.max(1.),
                    bounds.top() + (p.y - old.top()) * bounds.size.height / old.size.height.max(1.),
                )
            })
            .collect();
        shape.bounds = bounds;
        shape
    }
    pub fn usable(&self) -> bool {
        match self.tool {
            Tool::Arrow => self.bounds.size.width.hypot(self.bounds.size.height) >= MIN_DRAW_SIZE,
            Tool::Freehand => self.points.len() >= 2,
            Tool::Text => !self.text.trim().is_empty(),
            _ => {
                self.bounds.size.width >= MIN_DRAW_SIZE && self.bounds.size.height >= MIN_DRAW_SIZE
            }
        }
    }
}

pub fn between(a: Point<f32>, b: Point<f32>) -> Bounds<f32> {
    Bounds::new(
        point(a.x.min(b.x), a.y.min(b.y)),
        size((a.x - b.x).abs(), (a.y - b.y).abs()),
    )
}

pub fn handles(b: Bounds<f32>) -> [Point<f32>; 8] {
    let c = b.center();
    [
        b.origin,
        point(c.x, b.top()),
        b.top_right(),
        point(b.right(), c.y),
        b.bottom_right(),
        point(c.x, b.bottom()),
        b.bottom_left(),
        point(b.left(), c.y),
    ]
}
