use super::{table::display_width, Template};
use anyhow::{ensure, Result};

// 以下容量来自各原生文本框的可用宽高，宽度以半角字符估算。
pub(super) struct Layout {
    pub compact: bool,
    cover: (usize, usize),
    heading: (usize, usize),
    body_line: usize,
    page_units: usize,
}

impl Layout {
    pub fn new(template: Template, compact: bool) -> Self {
        let (cover, heading, width, units) = match template {
            Template::Split => ((24, 4), (14, 7), 40, 11),
            Template::Spotlight => ((23, 3), (40, 2), 54, 7),
            _ => ((32, 3), (44, 2), 56, 8),
        };
        Self {
            compact,
            cover,
            heading,
            body_line: if compact { width * 11 / 10 } else { width },
            page_units: if compact { units + 2 } else { units },
        }
    }

    pub fn title(&self, text: &str, cover: bool) -> Result<()> {
        let (line, max_lines) = if cover { self.cover } else { self.heading };
        let lines: usize = text
            .split('\n')
            .map(|s| display_width(s).div_ceil(line).max(1))
            .sum();
        ensure!(
            lines <= max_lines,
            "title exceeds this layout; use a shorter heading or a wider template"
        );
        Ok(())
    }

    pub fn pages<'a>(&self, paragraphs: &'a [String]) -> Vec<Vec<&'a str>> {
        let mut pages = Vec::new();
        let mut current = Vec::new();
        let mut used = 0;
        let limit = (self.page_units - 1) * self.body_line;
        for line in paragraphs.iter().flat_map(|p| p.split('\n')) {
            let mut rest = line.strip_suffix('\r').unwrap_or(line);
            loop {
                let (piece, next) = split_at_break(rest, limit);
                let cost = display_width(piece).div_ceil(self.body_line).max(1) + 1;
                if used + cost > self.page_units {
                    pages.push(std::mem::take(&mut current));
                    used = 0;
                }
                current.push(piece);
                used += cost;
                if next.is_empty() {
                    break;
                }
                rest = next;
            }
        }
        pages.push(current);
        pages
    }
}

fn split_at_break(text: &str, limit: usize) -> (&str, &str) {
    let mut width = 0;
    let mut boundary = None;
    for (index, ch) in text.char_indices() {
        width += if ch.is_ascii() { 1 } else { 2 };
        if width > limit {
            return text.split_at(boundary.unwrap_or(index));
        }
        if width >= limit / 2 && (ch.is_whitespace() || "。；，！？、.!?;,".contains(ch)) {
            boundary = Some(index + ch.len_utf8());
        }
    }
    (text, "")
}
