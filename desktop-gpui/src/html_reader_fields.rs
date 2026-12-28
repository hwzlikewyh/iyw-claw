use super::{attribute, supported_attrs, tag};
use crate::appearance::Colors;
use gpui_kit::*;
use markup5ever_rcdom::{Handle, NodeData};

#[path = "html_reader_field_view.rs"]
mod view;

const MAX_FIELDS: usize = 12;
const MAX_CELL_CHARS: usize = 512;
const FIELD_WIDTH: f32 = 11.25;
const FIELD_GAP: f32 = 0.875;
const MAX_COLUMNS: u16 = 4;
const LABEL_LINE: f32 = 1.3125;

pub(crate) struct Field {
    label: SharedString,
    value: SharedString,
    note: Option<SharedString>,
    strong: bool,
    value_first: bool,
    ink: Option<Hsla>,
}

// 只处理明确标识为标签和值的重复结构。混合段落和嵌套内容交回富文本解析。
pub(super) fn group(node: &Handle, hints: &super::stylesheet::Hints) -> Option<Vec<Field>> {
    let children = blocks(node)?;
    if !(2..=MAX_FIELDS).contains(&children.len()) {
        return None;
    }
    if super::blocks::class(node)
        .split_ascii_whitespace()
        .any(|c| matches!(c, "stats" | "kpi"))
    {
        if let Some(fields) = children.iter().map(compact).collect::<Option<Vec<_>>>() {
            return Some(fields);
        }
    }
    let fields = children
        .iter()
        .map(|n| field(n, hints))
        .collect::<Option<Vec<_>>>()?;
    let detailed = fields.first()?.note.is_some();
    fields
        .iter()
        .all(|f| f.note.is_some() == detailed)
        .then_some(fields)
}

pub(super) fn definitions(node: &Handle) -> Option<Vec<Field>> {
    let cells = super::blocks::elements(node)?;
    if cells.is_empty() || cells.len() % 2 != 0 || cells.len() > MAX_FIELDS * 2 {
        return None;
    }
    cells
        .chunks_exact(2)
        .map(|pair| {
            if tag(&pair[0]) != "dt" || tag(&pair[1]) != "dd" {
                return None;
            }
            Some(Field {
                label: content(&pair[0])?,
                value: content(&pair[1])?,
                note: None,
                strong: false,
                value_first: false,
                ink: None,
            })
        })
        .collect()
}

fn blocks(node: &Handle) -> Option<Vec<Handle>> {
    let mut items = Vec::new();
    for child in node.children.borrow().iter() {
        match &child.data {
            NodeData::Text { contents } if contents.borrow().trim().is_empty() => {}
            NodeData::Comment { .. } => {}
            NodeData::Element { attrs, .. }
                if tag(child) == "div" && supported_attrs(&attrs.borrow(), true) =>
            {
                items.push(child.clone());
                if items.len() > MAX_FIELDS {
                    return None;
                }
            }
            _ => return None,
        }
    }
    Some(items)
}

fn field(node: &Handle, hints: &super::stylesheet::Hints) -> Option<Field> {
    let cells = blocks(node)?;
    let note = match cells.as_slice() {
        [_, _] => None,
        [_, _, extra] => Some(cell(extra, &["note", "hint", "description"])?),
        _ => return None,
    };
    let label = cell(&cells[0], &["lab", "label", "key"])?;
    let value = cell(&cells[1], &["val", "value"])?;
    let strong = cells[1]
        .children
        .borrow()
        .iter()
        .any(|n| matches!(tag(n), "b" | "strong"));
    let key = super::blocks::class(&cells[1]);
    let ink = hints
        .ink(&format!("{} {key}", super::blocks::class(node)))
        .or_else(|| hints.ink(&key));
    Some(Field {
        label,
        value,
        note,
        strong,
        value_first: false,
        ink,
    })
}

fn compact(node: &Handle) -> Option<Field> {
    let parts = super::blocks::elements(node)?;
    let [value, label] = parts.as_slice() else {
        return None;
    };
    if !matches!(tag(value), "b" | "strong") || tag(label) != "span" {
        return None;
    }
    Some(Field {
        label: content(label)?,
        value: content(value)?,
        note: None,
        strong: true,
        value_first: true,
        ink: None,
    })
}

fn cell(node: &Handle, classes: &[&str]) -> Option<SharedString> {
    let NodeData::Element { attrs, .. } = &node.data else {
        return None;
    };
    let attrs = attrs.borrow();
    if !attribute(&attrs, "class")?
        .split_ascii_whitespace()
        .any(|class| classes.contains(&class.rsplit(['-', '_']).next().unwrap_or_default()))
    {
        return None;
    }
    content(node)
}

fn content(node: &Handle) -> Option<SharedString> {
    let mut text = String::new();
    collect(node, &mut text, 0)?;
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty() && text.chars().count() <= MAX_CELL_CHARS).then(|| text.into())
}

fn collect(node: &Handle, text: &mut String, depth: usize) -> Option<()> {
    if depth > 3 {
        return None;
    }
    for child in node.children.borrow().iter() {
        match &child.data {
            NodeData::Text { contents } => text.push_str(&contents.borrow()),
            NodeData::Element { attrs, .. }
                if matches!(tag(child), "strong" | "b" | "span" | "em")
                    && supported_attrs(&attrs.borrow(), true) =>
            {
                collect(child, text, depth + 1)?
            }
            _ => return None,
        }
    }
    Some(())
}

impl Field {
    pub(crate) fn text_bytes(&self) -> usize {
        self.label.len() + self.value.len() + self.note.as_ref().map_or(0, |n| n.len())
    }

    pub(crate) fn columns(width: f32) -> u16 {
        let fit = ((width + FIELD_GAP) / (FIELD_WIDTH + FIELD_GAP)).floor() as u16;
        fit.clamp(1, MAX_COLUMNS)
    }

    pub(crate) fn metric_group(&self) -> bool {
        self.note.is_some() || self.value_first
    }
}
