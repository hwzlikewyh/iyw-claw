use super::*;

pub(super) fn label_text(node: &Handle) -> Option<SharedString> {
    let result = direct_text(node)?;
    (!result.is_empty()).then(|| result.into())
}

fn direct_text(node: &Handle) -> Option<String> {
    let mut content = String::new();
    for child in node.children.borrow().iter() {
        match &child.data {
            NodeData::Text { contents } => content.push_str(&contents.borrow()),
            NodeData::Comment { .. } => (),
            NodeData::Element { attrs, .. } if supported_attrs(&attrs.borrow(), true) => match tag(child) {
                "br" => content.push(' '),
                "span" | "b" | "strong" => {
                    let text = short_text(child);
                    if child.children.borrow().iter().any(|c| !tag(c).is_empty()) {
                        return None;
                    }
                    content.push_str(&text);
                }
                _ => return None,
            },
            _ => return None,
        }
    }
    let result = content.split_whitespace().collect::<Vec<_>>().join(" ");
    (result.chars().count() <= MAX_CELL).then_some(result)
}

pub(super) fn inline_style(node: &Handle) -> Option<String> {
    let NodeData::Element { attrs, .. } = &node.data else {
        return None;
    };
    attribute(&attrs.borrow(), "style").map(str::to_owned)
}

#[derive(Clone, Copy)]
pub(super) struct Measure {
    fraction: f32,
    offset: f32,
}

impl Measure {
    // 只解析常量百分比与像素偏移。不能从标签反推柱宽。
    pub(super) fn parse(raw: &str) -> Option<Self> {
        let value = raw
            .strip_prefix("calc(")
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or(raw);
        let (fraction, offset) = if let Some((percent, adjustment)) = value.split_once('%') {
            let percent = percent.trim().parse::<f32>().ok()?;
            (percent / 100., adjustment.trim())
        } else {
            (0., value)
        };
        let offset = match offset {
            "" | "0" => 0.,
            other => other.strip_suffix("px")?.replace(' ', "").parse::<f32>().ok()?,
        };
        if !(0.0..=1.0).contains(&fraction) || !(-MAX_BAR_WIDTH_HINT..=MAX_BAR_WIDTH_HINT).contains(&offset) {
            return None;
        }
        Some(Self { fraction, offset })
    }

    pub(super) fn pixels(self, total: Pixels, scale: f32) -> Pixels {
        total * self.fraction + px(self.offset * scale)
    }
}

pub(super) fn bar_color(node: &Handle, style: &Hints, css: &str) -> Option<Hsla> {
    let key = class(node);
    style
        .color(css)
        .or_else(|| style.colors.get(&key).copied())
        .or_else(|| style.colors.get(key.split_ascii_whitespace().next()?).copied())
}

pub(super) fn legend(node: &Handle, style: &Hints) -> Option<Vec<(SharedString, Hsla)>> {
    let keys = elements(node)?;
    if keys.len() > MAX_TICKS {
        return None;
    }
    keys.iter().map(|item| legend_key(item, style)).collect()
}

fn legend_key(item: &Handle, style: &Hints) -> Option<(SharedString, Hsla)> {
    let parts = item.children.borrow();
    let [icon, text] = parts.as_slice() else {
        return None;
    };
    let NodeData::Element { attrs, .. } = &icon.data else {
        return None;
    };
    if tag(icon) != "i" || !supported_attrs(&attrs.borrow(), true) || !elements(icon)?.is_empty() {
        return None;
    }
    let NodeData::Text { contents } = &text.data else {
        return None;
    };
    let color = bar_color(icon, style, &inline_style(icon)?)?;
    let name = contents.borrow().trim().to_owned();
    (!name.is_empty() && name.chars().count() <= MAX_CELL).then(|| (name.into(), color))
}

#[derive(PartialEq)]
pub(super) struct Tick {
    pub label: SharedString,
    pub position: Option<f32>,
}

pub(super) fn axis_ticks(node: &Handle) -> Option<Vec<Tick>> {
    if class(node) != "axis" {
        return None;
    }
    let ticks = elements(node)?;
    if !(2..=MAX_TICKS).contains(&ticks.len()) {
        return None;
    }
    ticks
        .iter()
        .map(|tick| {
            let position = inline_style(tick)
                .and_then(|s| Measure::parse(property(&s, "left")?))
                .map(|v| v.fraction);
            Some(Tick {
                label: label_text(tick)?,
                position,
            })
        })
        .collect()
}

pub(super) fn read_rows(rows: &[Handle], styles: &Hints) -> Option<(Vec<Bar>, Vec<Tick>)> {
    if rows.len() > MAX_ROWS + 1 {
        return None;
    }
    let mut ticks = None;
    let mut bars = Vec::new();
    for row in rows {
        let pair = elements(row)?;
        let [name, track] = pair.as_slice() else {
            return None;
        };
        if class(track) == "axis" && direct_text(name)?.is_empty() {
            merge_axis(track, &mut ticks)?;
            continue;
        }
        let cells = elements(track)?;
        let parts = match cells.as_slice() {
            [inner, axis] if class(inner) == "rng" => {
                merge_axis(axis, &mut ticks)?;
                elements(inner)?
            }
            [inner] if class(inner) == "rng" => elements(inner)?,
            _ => cells,
        };
        bars.push(Bar::parse(label_text(name)?, &parts, styles)?);
    }
    if !(1..=MAX_ROWS).contains(&bars.len()) {
        return None;
    }
    Some((bars, ticks?))
}

fn merge_axis(node: &Handle, axis: &mut Option<Vec<Tick>>) -> Option<()> {
    let ticks = axis_ticks(node)?;
    if axis.as_ref().is_some_and(|old| *old != ticks) {
        return None;
    }
    *axis = Some(ticks);
    Some(())
}
