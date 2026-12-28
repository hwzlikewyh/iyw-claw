use super::*;
use serde::{Deserialize, Serialize};

// 在两种排版中用同一段正文、标题、表格、插图或图表作定位点。无法一一对应时按全文进度恢复。
#[derive(Default, Clone, Copy, Deserialize, Serialize)]
pub(in crate::html_document) struct Position {
    progress: f32,
    anchor: Option<Anchor>,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
enum Kind {
    Table,
    Image,
    Chart,
    Section,
    Subheading,
    Paragraph,
    Metrics,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
struct Anchor {
    kind: Kind,
    index: usize,
    count: usize,
    fraction: f32,
    viewport: f32,
}

impl Position {
    pub(in crate::html_document) fn parse(data: &str) -> Self {
        let mut value = serde_json::from_str::<Self>(data).unwrap_or_default();
        value.progress = value.progress.clamp(0., 1.);
        value.anchor = value.anchor.filter(|a| {
            a.index < a.count && (0.0..=1.).contains(&a.fraction) && (0.0..=1.).contains(&a.viewport)
        });
        value
    }

    pub(in crate::html_document) fn moved(&self) -> bool {
        self.progress > 0.
    }

    pub(in crate::html_document) fn script(&self) -> Option<String> {
        if self.progress <= 0. {
            return None;
        }
        let position = serde_json::to_string(self).ok()?;
        Some(format!(
            r#"(() => {{
 const root = document.scrollingElement;
 if (!root || root.scrollTop !== 0) return;
 const position = {position};
 const anchor = position.anchor;
 let top = Math.max(0,root.scrollHeight-root.clientHeight)*position.progress;
 if (anchor) {{
   const selector = {{Image:'img',Table:'table:not(:has(td > .card))',Chart:'.chart',Section:'h2',Subheading:'h3',Paragraph:'p:not(.card p,.callout p,table p,li p,figcaption p)',Metrics:'.stats,.kpi'}}[anchor.kind];
   const nodes = document.querySelectorAll(selector);
   if (nodes.length === anchor.count) {{
     const current = nodes[anchor.index];
     const box = (current.closest('figure,td > .card') || current).getBoundingClientRect();
     if (box.height) top = box.top + box.height*anchor.fraction - root.clientHeight*anchor.viewport;
   }}
 }}
 root.scrollTo({{top,behavior:'instant'}});
}})()"#
        ))
    }
}

pub(in crate::html_document) const WEB_POSITION: &str = r#"(() => {
 const root = document.scrollingElement;
 if (!root) return {progress:0};
 const h = root.clientHeight;
 const extent = root.scrollHeight - h;
 const progress = extent > 0 ? Math.min(1, Math.max(0, root.scrollTop / extent)) : 0;
 let anchor = null, distance = h;
 if (progress > 0 && progress < 1) {
   for (const [kind, selector] of [['Image','img'],['Table','table:not(:has(td > .card))'],['Chart','.chart'],['Section','h2'],['Subheading','h3'],['Paragraph','p:not(.card p,.callout p,table p,li p,figcaption p)'],['Metrics','.stats,.kpi']]) {
     const nodes = document.querySelectorAll(selector);
     if (nodes.length > 384) continue;
     for (let index=0; index<nodes.length; index++) {
       const current = nodes[index];
       const box = (current.closest('figure,td > .card') || current).getBoundingClientRect();
       if (box.height <= 0 || box.bottom <= 0 || box.top >= h) continue;
       const center = Math.min(box.bottom, Math.max(box.top, h/2));
       const gap = Math.abs(center - h/2);
       if (gap >= distance) continue;
       distance = gap;
       anchor = {kind,index,count:nodes.length,fraction:(center-box.top)/box.height,viewport:center/h};
       if (gap === 0) return {progress,anchor};
     }
   }
 }
 return {progress,anchor};
})()"#;

impl Part {
    fn anchor_kind(&self) -> Option<Kind> {
        match self {
            Self::Pictures(_) => Some(Kind::Image),
            Self::Table(..) => Some(Kind::Table),
            Self::Chart(_) => Some(Kind::Chart),
            Self::Fields(items) if items.first().is_some_and(dom::Field::metric_group) => Some(Kind::Metrics),
            Self::Heading(..) | Self::Styled(_, Paragraph::Subheading(2)) => Some(Kind::Section),
            Self::Styled(_, Paragraph::Subheading(3)) => Some(Kind::Subheading),
            Self::Styled(_, Paragraph::Body | Paragraph::Lead | Paragraph::Subtitle | Paragraph::Note) => {
                Some(Kind::Paragraph)
            }
            _ => None,
        }
    }

    fn occurrences(&self, kind: Kind) -> usize {
        if let (Self::Pictures(items), Kind::Image) = (self, kind) {
            return items.len();
        }
        usize::from(self.anchor_kind() == Some(kind))
    }
}

impl Reading {
    pub(in crate::html_document) fn position(&self) -> Position {
        let offset = self.scroll.scroll_px_offset_for_scrollbar().y;
        // 未移动时直接返回原锚点，避免多列插图的不同图注高度造成来回漂移。
        if let Some((position, start)) = self.initial_position {
            if (offset - start).abs() < px(1.) {
                return position;
            }
        }
        let maximum = self.scroll.max_offset_for_scrollbar().y;
        if maximum <= px(0.) {
            return Position::default();
        }
        let progress = (-offset / maximum).clamp(0., 1.);
        let anchor = if progress > 0. && progress < 1. {
            self.anchor()
        } else {
            None
        };
        Position { progress, anchor }
    }

    fn anchor(&self) -> Option<Anchor> {
        let viewport = self.scroll.viewport_bounds();
        let center = viewport.center().y;
        let mut best = viewport.size.height;
        let mut result = None;
        for index in self.scroll.logical_scroll_top().item_ix..self.parts.len() {
            let Some(bounds) = self.scroll.bounds_for_item(index) else {
                continue;
            };
            if bounds.top() >= viewport.bottom() {
                break;
            }
            if bounds.is_empty() || bounds.bottom() <= viewport.top() {
                continue;
            }
            let (top, height) = self.content_extent(index, bounds);
            let point = center.clamp(top, top + height);
            let gap = (point - center).abs();
            if gap >= best {
                continue;
            }
            let Some(kind) = self.parts[index].anchor_kind() else {
                continue;
            };
            best = gap;
            let (columns, rows) = self.picture_grid(index);
            let relative = ((point - top) / height) * rows as f32;
            let row = (relative.floor() as usize).min(rows - 1);
            let first: usize = self.parts[..index].iter().map(|p| p.occurrences(kind)).sum();
            result = Some(Anchor {
                kind,
                index: first + row * columns,
                count: self.parts.iter().map(|p| p.occurrences(kind)).sum(),
                fraction: relative - row as f32,
                viewport: (point - viewport.top()) / viewport.size.height,
            });
        }
        result
    }

    pub(super) fn restore(&mut self, position: Position) {
        let offset = position
            .anchor
            .and_then(|anchor| self.anchor_offset(anchor))
            .unwrap_or_else(|| self.scroll.max_offset_for_scrollbar().y * position.progress);
        self.scroll.set_offset_from_scrollbar(point(px(0.), -offset));
        self.initial_position = Some((position, self.scroll.scroll_px_offset_for_scrollbar().y));
    }

    fn content_extent(&self, index: usize, area: Bounds<Pixels>) -> (Pixels, Pixels) {
        let gap = self.row_gap(index).min(area.size.height);
        (area.top() + gap, (area.size.height - gap).max(px(1.)))
    }

    // 窄窗会把同一组图片拆至多行。以所在行的首图为锚点，避免总跳回第一行。
    fn picture_grid(&self, index: usize) -> (usize, usize) {
        let Part::Pictures(items) = &self.parts[index] else {
            return (1, 1);
        };
        let columns = self.layout.gallery_columns(items.len());
        (columns, items.len().div_ceil(columns).max(1))
    }

    fn anchor_offset(&self, anchor: Anchor) -> Option<Pixels> {
        let count: usize = self.parts.iter().map(|p| p.occurrences(anchor.kind)).sum();
        if count != anchor.count {
            return None;
        }
        let mut remaining = anchor.index;
        for (i, part) in self.parts.iter().enumerate() {
            let step = part.occurrences(anchor.kind);
            if remaining < step {
                let area = self.scroll.bounds_for_item(i)?;
                let view = self.scroll.viewport_bounds();
                let (top, height) = self.content_extent(i, area);
                let (columns, rows) = self.picture_grid(i);
                let fraction = ((remaining / columns) as f32 + anchor.fraction) / rows as f32;
                return Some(
                    top - view.top() + height * fraction
                        - view.size.height * anchor.viewport
                        - self.scroll.scroll_px_offset_for_scrollbar().y,
                );
            }
            remaining -= step;
        }
        None
    }
}
