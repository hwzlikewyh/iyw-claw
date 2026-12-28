use super::*;

pub(crate) struct BarList(Vec<Bar>);

impl BarList {
    // 普通栅格中连续的“标签、进度条、数值”仍使用区间图的文字与位置校验。
    pub(in crate::html_document::reader::dom) fn parse(
        node: &Handle,
        kind: &str,
        style: &Hints,
    ) -> Option<Self> {
        if !matches!(kind, "bar" | "bars" | "crit") {
            return None;
        }
        let items = elements(node)?;
        if items.is_empty() || items.len() % 3 != 0 || items.len() > MAX_ROWS * 3 {
            return None;
        }
        let bars = items
            .chunks_exact(3)
            .map(|row| {
                let [name, track, caption] = row else { return None };
                let children = elements(track)?;
                let [mark] = children.as_slice() else { return None };
                if !elements(mark)?.is_empty() {
                    return None;
                }
                let key = match (tag(mark), class(track).as_str()) {
                    ("i", "bar" | "bar gold") => format!("{} i", class(track)),
                    ("div", "track") => format!("bar {}", class(mark)),
                    _ => return None,
                };
                let css = inline_style(mark)?;
                let color = style.color(&css).or_else(|| style.colors.get(&key).copied())?;
                Some(Bar {
                    label: label_text(name)?,
                    value: label_text(caption)?,
                    segment: Some(Segment {
                        left: Measure::parse("0")?,
                        width: Measure::parse(property(&css, "width")?)?,
                        minimum: 0.,
                        color,
                    }),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self(bars))
    }

    pub(in crate::html_document::reader::dom) fn bytes(&self) -> usize {
        self.0.iter().map(|bar| bar.label.len() + bar.value.len()).sum()
    }

    pub(crate) fn render(&self, c: Colors, narrow: bool) -> Div {
        v_flex()
            .w_full()
            .min_w_0()
            .gap_1()
            .children(self.0.iter().enumerate().map(|(i, b)| b.render(i, (c, narrow))))
    }
}
