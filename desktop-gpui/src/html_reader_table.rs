use super::blocks::{class, elements, property, Hints};
use super::*;
use std::ops::Range;

const MAX_COLUMNS: usize = 16;
const MAX_ROWS: usize = 64;
const MAX_CELL_BYTES: usize = 8192;
const MAX_WIDTH: f32 = 640.;
const MIN_WIDTH: f32 = 56.;
const MAX_BADGE_CHARS: usize = 12;
const NEUTRAL_INK: u32 = 0x727272;

pub(crate) struct ReportTable {
    pub caption: Option<SharedString>,
    pub rows: Vec<Vec<ReportCell>>,
    pub columns: Vec<Column>,
}

pub(crate) struct Column {
    pub width: Option<f32>,
    pub minimum: f32,
    pub weight: f32,
}

pub(crate) struct ReportCell {
    pub value: SharedString,
    pub emphasis: Vec<Range<usize>>,
    pub muted: Option<Range<usize>>,
    pub badge: Option<Hsla>,
    pub header: bool,
}

impl ReportTable {
    // 只接受规则行列，其他表格交给原来的富文本组件处理。
    pub(super) fn parse(node: &Handle, hints: &Hints) -> Option<Self> {
        let parts = elements(node)?;
        let mut caption = None;
        let mut rows = Vec::new();
        for part in parts {
            match tag(&part) {
                "caption" if caption.is_none() => caption = Some(plain(&part)?),
                "thead" | "tbody" | "tfoot" => rows.extend(elements(&part)?),
                "tr" => rows.push(part),
                _ => return None,
            }
        }
        if !(1..=MAX_ROWS).contains(&rows.len()) {
            return None;
        }
        let headers = elements(&rows[0])?;
        if !(1..=MAX_COLUMNS).contains(&headers.len()) {
            return None;
        }
        let mut columns = headers.iter().map(Column::new).collect::<Vec<_>>();
        let rows = rows
            .iter()
            .map(|row| parse_row(row, hints, &mut columns))
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            caption,
            rows,
            columns,
        })
    }

    pub(super) fn bytes(&self) -> usize {
        self.caption.as_ref().map_or(0, |s| s.len())
            + self
                .rows
                .iter()
                .flatten()
                .map(|cell| cell.value.len())
                .sum::<usize>()
    }
}

fn parse_row(node: &Handle, hints: &Hints, columns: &mut [Column]) -> Option<Vec<ReportCell>> {
    if tag(node) != "tr" {
        return None;
    }
    let cells = elements(node)?;
    if cells.len() != columns.len() {
        return None;
    }
    cells
        .iter()
        .zip(columns)
        .map(|(cell, column)| {
            let result = ReportCell::read(cell, hints)?;
            column.measure(&result, class(cell) == "num");
            Some(result)
        })
        .collect()
}

fn plain(node: &Handle) -> Option<SharedString> {
    let mut result = String::new();
    for child in node.children.borrow().iter() {
        let NodeData::Text { contents } = &child.data else {
            return None;
        };
        result.push_str(&contents.borrow());
    }
    let text = result.split_whitespace().collect::<Vec<_>>().join(" ");
    (text.len() <= MAX_CELL_BYTES).then(|| text.into())
}

impl ReportCell {
    fn read(node: &Handle, hints: &Hints) -> Option<Self> {
        if !matches!(tag(node), "th" | "td") {
            return None;
        }
        let mut cell = Self {
            value: SharedString::default(),
            emphasis: Vec::new(),
            muted: None,
            badge: None,
            header: tag(node) == "th",
        };
        let mut value = String::new();
        for child in node.children.borrow().iter() {
            match &child.data {
                NodeData::Text { contents } => value.push_str(&contents.borrow()),
                NodeData::Comment { .. } => {}
                NodeData::Element { attrs, .. } if supported_attrs(&attrs.borrow(), true) => {
                    cell.inline(child, &mut value, hints)?;
                }
                _ => return None,
            }
        }
        if value.len() > MAX_CELL_BYTES || (cell.badge.is_some() && value.chars().count() > MAX_BADGE_CHARS) {
            return None;
        }
        cell.value = value.into();
        Some(cell)
    }

    fn inline(&mut self, node: &Handle, value: &mut String, hints: &Hints) -> Option<()> {
        if tag(node) == "br" {
            value.push('\n');
            return Some(());
        }
        let start = value.len();
        value.push_str(&plain(node)?);
        let range = start..value.len();
        let key = class(node);
        match tag(node) {
            "strong" | "b" => self.emphasis.push(range),
            "span" if key == "mut" && self.muted.is_none() => self.muted = Some(range),
            "span" if key.split_ascii_whitespace().any(|c| c == "ev") => {
                self.badge = Some(
                    hints
                        .ink(&key)
                        .or_else(|| hints.ink("ev"))
                        .unwrap_or_else(|| rgb(NEUTRAL_INK).into()),
                );
            }
            "span" => {}
            _ => return None,
        }
        Some(())
    }
}

impl Column {
    fn new(node: &Handle) -> Self {
        let width = match &node.data {
            NodeData::Element { attrs, .. } => attribute(&attrs.borrow(), "style")
                .and_then(|style| property(style, "width"))
                .and_then(|s| s.strip_suffix("px")?.trim().parse::<f32>().ok())
                .filter(|w| (MIN_WIDTH..=MAX_WIDTH).contains(w)),
            _ => None,
        };
        Self {
            width,
            minimum: MIN_WIDTH,
            weight: 1.,
        }
    }

    fn measure(&mut self, cell: &ReportCell, numeric: bool) {
        const CELL_PADDING: f32 = 22.;
        const CHINESE: f32 = 13.5;
        const LATIN: f32 = 7.25;
        const MIN_WRAP: f32 = 145.;
        const MAX_NUMERIC: f32 = 240.;
        let width = cell
            .value
            .lines()
            .map(|line| {
                line.chars()
                    .map(|c| if c.is_ascii() { LATIN } else { CHINESE })
                    .sum::<f32>()
            })
            .fold(0., f32::max)
            + CELL_PADDING;
        let floor = if cell.badge.is_some() {
            width + 14.
        } else if numeric {
            width.min(MAX_NUMERIC)
        } else {
            width.min(MIN_WRAP)
        };
        if cell.badge.is_some() {
            self.width = self.width.map(|width| width.max(floor));
        }
        self.minimum = self.minimum.max(floor);
        self.weight = self.weight.max(width.min(MAX_WIDTH));
    }
}

impl Hints {
    pub(super) fn ink(&self, key: &str) -> Option<Hsla> {
        self.colors.get(&format!("ink:{key}")).copied()
    }
}
