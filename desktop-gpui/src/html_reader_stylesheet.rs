use super::cover::aspect_ratio;
use super::*;

const MAX_CLASSES: usize = 128;
const MAX_STYLESHEET: usize = 128 * 1024;
const MAX_COLUMNS: usize = 6;

#[derive(Default)]
pub(super) struct Hints {
    pub(super) aspect: HashMap<String, f32>,
    columns: HashMap<String, usize>,
    pub(super) report: Option<ReportStyle>,
    pub(super) wrapped: bool,
    pub(super) colors: HashMap<String, Hsla>,
}

impl Hints {
    // 阅读视图仅采集有限的排版提示，不执行样式脚本，也不解析外部资源。
    pub(super) fn collect(&mut self, node: &Handle) -> Option<()> {
        let children = node.children.borrow();
        let Some(NodeData::Text { contents }) = children.first().map(|c| &c.data) else {
            return Some(());
        };
        let css = contents.borrow();
        if css.len() > MAX_STYLESHEET {
            return None;
        }
        let screen = css.split("@media print").next()?;
        for rule in screen.split('}') {
            let Some((selector, body)) = rule.split_once('{') else {
                continue;
            };
            if self.colors.len() + self.columns.len() + self.aspect.len() >= MAX_CLASSES {
                break;
            }
            let selector = selector.trim();
            if selector == ".wrap" && property(body, "max-width").is_some() {
                self.report = ReportStyle::from_wrapper(body);
            } else if selector == ".page" && self.report.is_none() {
                self.report = ReportStyle::from_print(body);
            }
            if let Some(report) = self.report.as_mut() {
                report.rule(selector, body);
            }
            if selector == ":root" {
                self.variables(body);
            } else if let Some(class) = selector.strip_prefix('.') {
                self.class_style(class, body);
            }
        }
        Some(())
    }

    fn variables(&mut self, block: &str) {
        for raw in block.split(';') {
            let Some((key, value)) = raw.split_once(':') else {
                continue;
            };
            if !key.trim().starts_with("--") || self.colors.len() >= MAX_CLASSES {
                continue;
            }
            if let Ok(color) = Rgba::try_from(value.trim()) {
                self.colors.insert(key.trim().into(), color.into());
            }
        }
    }

    fn class_style(&mut self, class: &str, block: &str) {
        if let Some(key) = class.strip_suffix(" img") {
            if let Some(ratio) = property(block, "aspect-ratio").and_then(aspect_ratio) {
                self.aspect.insert(key.replace('.', " "), ratio);
            }
        }
        if let Some(count) = column_count(block) {
            self.columns.insert(class.into(), count);
        }
        let key = class.replace('.', " ");
        let key = key.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
        if let Some(color) = self.color(block) {
            self.colors.insert(key.clone(), color);
        }
        if let Some(color) = property(block, "color").and_then(|raw| self.resolve(raw)) {
            self.colors.insert(format!("ink:{key}"), color);
        }
    }

    pub(super) fn color(&self, style: &str) -> Option<Hsla> {
        let color = property(style, "background-color").or_else(|| property(style, "background"))?;
        self.resolve(color)
    }

    fn resolve(&self, color: &str) -> Option<Hsla> {
        if let Some(name) = color.strip_prefix("var(").and_then(|t| t.strip_suffix(')')) {
            self.colors.get(name.trim()).copied()
        } else {
            Rgba::try_from(color).ok().map(Into::into)
        }
    }

    pub(in crate::html_document::reader::dom) fn grid(&self, node: &Handle) -> Option<usize> {
        let NodeData::Element { attrs, .. } = &node.data else {
            return None;
        };
        let attrs = attrs.borrow();
        attribute(&attrs, "style").and_then(column_count).or_else(|| {
            attribute(&attrs, "class")?
                .split_ascii_whitespace()
                .find_map(|k| self.columns.get(k).copied())
        })
    }
}

pub(super) fn property<'a>(style: &'a str, name: &str) -> Option<&'a str> {
    style
        .split(';')
        .rev()
        .filter_map(|s| s.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim())
}

fn column_count(style: &str) -> Option<usize> {
    let value = property(style, "grid-template-columns")?;
    let n = if let Some(repeat) = value.strip_prefix("repeat(").and_then(|s| s.strip_suffix(')')) {
        let (count, track) = repeat.split_once(',')?;
        if !matches!(track.trim(), "1fr" | "minmax(0,1fr)" | "minmax(0, 1fr)") {
            return None;
        }
        count.trim().parse::<usize>().ok()?
    } else {
        if !value.split_ascii_whitespace().all(|v| v == "1fr") {
            return None;
        }
        value.split_ascii_whitespace().count()
    };
    (2..=MAX_COLUMNS).contains(&n).then_some(n)
}

const CSS_REM: f32 = 16.;
const CHARACTER_WIDTH: f32 = 0.55;
const MIN_CONTRAST: f32 = 4.5;

#[derive(Clone, Copy)]
pub(crate) struct ReportStyle {
    pub width: f32,
    pub inset: f32,
    pub top: f32,
    pub header_end: f32,
    pub title: f32,
    pub leading: f32,
    pub subtitle_width: f32,
    pub subtitle_gap: f32,
    pub section_gap: f32,
    palette: Option<[Hsla; 6]>,
}

fn number(value: &str, suffix: &str, range: std::ops::RangeInclusive<f32>) -> Option<f32> {
    let n = value.trim().strip_suffix(suffix)?.parse().ok()?;
    range.contains(&n).then_some(n)
}

impl ReportStyle {
    fn from_wrapper(body: &str) -> Option<Self> {
        let width = number(property(body, "max-width")?, "px", 560.0..=1200.0)?;
        let inset = property(body, "padding")?.split_whitespace().nth(1)?;
        let inset = number(inset, "px", 8.0..=48.0)?;
        Some(Self::sheet(width, inset))
    }

    pub(super) fn sheet(width: f32, inset: f32) -> Self {
        Self {
            width: width / CSS_REM,
            inset: inset / CSS_REM,
            top: 3.5,
            header_end: 2.,
            title: 1.8125,
            leading: 1.4,
            subtitle_width: 36.,
            subtitle_gap: 1.5,
            section_gap: 2.75,
            palette: None,
        }
    }

    fn rule(&mut self, selector: &str, body: &str) {
        match selector {
            "header" => {
                let mut padding = property(body, "padding").unwrap_or_default().split_whitespace();
                if let Some(v) = padding.next().and_then(|s| number(s, "px", 16.0..=88.0)) {
                    self.top = v / CSS_REM;
                }
                if let Some(v) = padding.nth(1).and_then(|s| number(s, "px", 8.0..=60.0)) {
                    self.header_end = v / CSS_REM;
                }
            }
            "h1" | ".cover h1" => {
                if let Some(size) = property(body, "font-size").and_then(|s| number(s, "px", 20.0..=40.0)) {
                    self.title = size / CSS_REM;
                }
                if let Some(line) = property(body, "line-height").and_then(|s| number(s, "", 1.1..=1.75)) {
                    self.leading = line;
                }
            }
            ".sub" => {
                if let Some(width) = property(body, "max-width").and_then(|s| number(s, "ch", 36.0..=110.0)) {
                    self.subtitle_width = width * CHARACTER_WIDTH * 0.9375;
                }
                let bottom = property(body, "margin").and_then(|s| s.split_whitespace().nth(2));
                if let Some(gap) = bottom.and_then(|s| number(s, "px", 8.0..=40.0)) {
                    self.subtitle_gap = gap / CSS_REM;
                }
            }
            "h2" => {
                let top = property(body, "margin").and_then(|s| s.split_whitespace().next());
                if let Some(gap) = top.and_then(|s| number(s, "px", 12.0..=64.0)) {
                    self.section_gap = gap / CSS_REM;
                }
            }
            _ => {}
        }
    }

    pub(crate) fn colors(&self, mut c: Colors) -> Colors {
        let Some([page, surface, ink, secondary, grid, accent]) = self.palette else {
            return c;
        };
        if c.dark != (page.l < ink.l) {
            return c;
        }
        c.background = page;
        c.foreground = ink;
        c.panel = surface;
        c.muted_fg = secondary;
        c.border = grid;
        c.primary = accent;
        c
    }
}

impl Hints {
    pub(super) fn report_style(&self) -> Option<ReportStyle> {
        let mut report = self.report.filter(|_| self.wrapped)?;
        report.palette = self.palette();
        Some(report)
    }

    fn palette(&self) -> Option<[Hsla; 6]> {
        let get = |name: &str| self.colors.get(name).copied().filter(|color| color.a == 1.);
        let page = get("--page")?;
        let surface = get("--surface-1")?;
        let ink = get("--text-primary")?;
        let secondary = get("--text-secondary")?;
        let grid = get("--grid")?;
        let accent = get("--series-1")?;
        for background in [page, surface] {
            if contrast(ink, background).min(contrast(secondary, background)) < MIN_CONTRAST {
                return None;
            }
        }
        Some([page, surface, ink, secondary, grid, accent])
    }
}

pub(super) fn readable(ink: Hsla, bg: Hsla, fallback: Hsla) -> Hsla {
    let color = bg.blend(ink);
    if contrast(color, bg) >= MIN_CONTRAST {
        return color;
    }
    let stronger = color.blend(fallback.opacity(0.32));
    if contrast(stronger, bg) >= MIN_CONTRAST {
        stronger
    } else {
        fallback
    }
}

pub(super) use crate::appearance_palette::contrast;
