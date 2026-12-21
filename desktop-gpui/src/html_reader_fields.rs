use super::{attribute, supported_attrs, tag};
use crate::appearance::Colors;
use gpui_kit::{
    base::SelectableText,
    component::{h_flex, v_flex},
    *,
};
use markup5ever_rcdom::{Handle, NodeData};

const MAX_FIELDS: usize = 12;
const MAX_CELL_CHARS: usize = 512;
const FIELD_WIDTH: f32 = 12.;

pub(crate) struct Field {
    label: SharedString,
    value: SharedString,
    note: Option<SharedString>,
}

// 只处理明确标识为标签和值的重复结构。混合段落和嵌套内容交回富文本解析。
pub(super) fn group(node: &Handle) -> Option<Vec<Field>> {
    let children = blocks(node)?;
    if !(2..=MAX_FIELDS).contains(&children.len()) {
        return None;
    }
    let fields = children.iter().map(field).collect::<Option<Vec<_>>>()?;
    let detailed = fields.first()?.note.is_some();
    fields
        .iter()
        .all(|f| f.note.is_some() == detailed)
        .then_some(fields)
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

fn field(node: &Handle) -> Option<Field> {
    let cells = blocks(node)?;
    let note = match cells.as_slice() {
        [_, _] => None,
        [_, _, extra] => Some(cell(extra, &["note", "hint", "description"])?),
        _ => return None,
    };
    let label = cell(&cells[0], &["lab", "label", "key"])?;
    let value = cell(&cells[1], &["val", "value"])?;
    Some(Field { label, value, note })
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

    pub(crate) fn block(index: usize, fields: &[Self], c: Colors) -> AnyElement {
        let group = ("reader-fields", index);
        if fields.first().is_some_and(|f| f.note.is_some()) {
            return h_flex()
                .id(group)
                .w_full()
                .min_w_0()
                .flex_wrap()
                .items_stretch()
                .gap_3()
                .children(fields.iter().enumerate().map(|(i, f)| f.metric(i, c)))
                .into_any_element();
        }
        v_flex()
            .id(group)
            .w_full()
            .gap_1p5()
            .px_4()
            .py_3()
            .rounded(rems(0.625))
            .border_1()
            .border_color(c.border)
            .bg(c.muted.opacity(0.28))
            .children(fields.iter().enumerate().map(|(i, f)| f.row(i, c)))
            .into_any_element()
    }

    fn row(&self, i: usize, c: Colors) -> Div {
        h_flex()
            .w_full()
            .min_w_0()
            .items_start()
            .gap_3()
            .text_size(rems(0.8125))
            .line_height(rems(1.375))
            .child(
                div()
                    .w(rems(4.75))
                    .flex_shrink_0()
                    .text_color(c.muted_fg)
                    .child(SelectableText::new(("label", i), self.label.clone()).in_paint_order()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(SelectableText::new(("value", i), self.value.clone()).in_paint_order()),
            )
    }

    fn metric(&self, i: usize, c: Colors) -> Div {
        v_flex()
            .flex_grow(1.)
            .flex_basis(rems(FIELD_WIDTH))
            .min_w_0()
            .gap_1p5()
            .p_3()
            .rounded(rems(0.625))
            .border_1()
            .border_color(c.border)
            .text_xs()
            .line_height(rems(1.15))
            .text_color(c.muted_fg)
            .child(SelectableText::new(("label", i), self.label.clone()).in_paint_order())
            .child(
                div()
                    .text_size(rems(1.375))
                    .line_height(rems(1.8))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.foreground)
                    .child(SelectableText::new(("value", i), self.value.clone()).in_paint_order()),
            )
            .children(
                self.note
                    .iter()
                    .map(|note| SelectableText::new(("note", i), note.clone()).in_paint_order()),
            )
    }
}
