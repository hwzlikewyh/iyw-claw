use super::stylesheet::{contrast, property, readable, Hints};
use super::*;

const PIXELS_PER_MM: f32 = 96. / 25.4;
const MIN_COVER_CONTRAST: f32 = 4.5;

#[derive(Clone, Copy)]
pub(crate) struct Cover {
    pub end: usize,
    paper: Hsla,
    ink: Hsla,
    muted: Hsla,
    accent: Hsla,
}

impl Cover {
    fn new(styles: &Hints) -> Option<Self> {
        let paper = *styles.colors.get("cover")?;
        let ink = styles.ink("cover")?;
        if paper.a != 1. || ink.a != 1. || contrast(paper, ink) < MIN_COVER_CONTRAST {
            return None;
        }
        let muted = readable(styles.ink("cv-meta").unwrap_or(ink), paper, ink);
        let accent = styles.colors.get("cv-rule").copied().unwrap_or(ink);
        Some(Self {
            end: 0,
            paper,
            ink,
            muted,
            accent,
        })
    }

    pub(crate) fn surface(self, c: Colors) -> Colors {
        Colors {
            background: self.paper,
            foreground: self.ink,
            muted_fg: self.muted,
            primary: self.accent,
            ..c
        }
    }
}

impl Reader {
    // 仅接管首页明确指定的纯文字封面。其余内容继续走原来的逐段排版。
    pub(super) fn cover(&mut self, node: &Handle, depth: usize) -> Option<bool> {
        if !self.content.parts.is_empty() || !self.html.trim().is_empty() {
            return Some(false);
        }
        let Some(mut cover) = Cover::new(&self.styles) else {
            return Some(false);
        };
        self.children(node, depth, true)?;
        self.flush();
        cover.end = self.content.parts.len();
        if self
            .content
            .parts
            .iter()
            .all(|p| matches!(p, Section::Styled(..) | Section::HeaderRule))
        {
            self.content.cover = Some(cover);
        }
        Some(true)
    }
}

impl ReportStyle {
    pub(super) fn from_print(block: &str) -> Option<Self> {
        let width = mm(property(block, "width")?, 140.0..=300.0)?;
        let padding = property(block, "padding")?.split_whitespace().nth(1)?;
        let inset = mm(padding, 4.0..=24.0)?;
        let mut sheet = Self::sheet(width, inset);
        sheet.top = 2.75;
        sheet.section_gap = 2.;
        Some(sheet)
    }
}

fn mm(input: &str, range: std::ops::RangeInclusive<f32>) -> Option<f32> {
    let n = input.strip_suffix("mm")?.parse().ok()?;
    range.contains(&n).then_some(n * PIXELS_PER_MM)
}

pub(super) fn aspect_ratio(value: &str) -> Option<f32> {
    let (num, den) = value.split_once('/')?;
    let n = num.trim().parse::<f32>().ok()?;
    let d = den.trim().parse::<f32>().ok()?;
    let ratio = n / d;
    (n > 0. && d > 0. && (0.5..=3.).contains(&ratio)).then_some(ratio)
}
