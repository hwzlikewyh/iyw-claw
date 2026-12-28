use super::blocks::{class, elements, property, Hints};
#[path = "html_reader_bars.rs"]
mod bars;
#[path = "html_reader_chart_values.rs"]
mod values;
use super::*;
pub(in crate::html_document::reader) use bars::BarList;
use gpui_kit::base::SelectableText;
use gpui_kit::prelude::FluentBuilder;
use values::{bar_color, inline_style, label_text, legend, Measure, Tick};

const MAX_ROWS: usize = 64;
const MAX_CELL: usize = 512;
const LABEL_WIDTH: f32 = 10.625;
const BAR_HEIGHT: f32 = 0.6875;
const ROW_GAP: f32 = 0.75;
const MIN_BAR_WIDTH: f32 = 4.;
const MAX_BAR_WIDTH_HINT: f32 = 16.;
const MAX_TICKS: usize = 12;
const VALUE_WIDTH: f32 = 5.5;

pub(crate) struct Chart {
    title: SharedString,
    legend: Vec<(SharedString, Hsla)>,
    bars: Vec<Bar>,
    ticks: Vec<Tick>,
}

struct Bar {
    label: SharedString,
    value: SharedString,
    segment: Option<Segment>,
}

#[derive(Clone, Copy)]
struct Segment {
    left: Measure,
    width: Measure,
    color: Hsla,
    minimum: f32,
}

// 只显示原始标签、数值与可解析的几何位置。
impl Chart {
    pub(super) fn parse(node: &Handle, style: &Hints) -> Option<Self> {
        let children = elements(node)?;
        let (heading, rows) = children.split_first()?;
        let title = label_text(heading)?;
        let (legend, rows) = match rows.split_first()? {
            (key, rest) if class(key) == "legend" => (legend(key, style)?, rest),
            _ => (Vec::new(), rows),
        };
        let (bars, ticks) = values::read_rows(rows, style)?;
        Some(Self {
            title,
            legend,
            bars,
            ticks,
        })
    }

    pub(super) fn bytes(&self) -> usize {
        self.title.len()
            + self
                .bars
                .iter()
                .map(|b| b.label.len() + b.value.len())
                .sum::<usize>()
            + self.ticks.iter().map(|s| s.label.len()).sum::<usize>()
            + self.legend.iter().map(|(s, _)| s.len()).sum::<usize>()
    }

    pub(crate) fn render(&self, c: Colors, narrow: bool) -> Div {
        let title = SelectableText::new("chart-title", self.title.clone()).in_paint_order();
        let ticks = h_flex()
            .id("report-chart-axis")
            .role(Role::Group)
            .aria_label(
                self.ticks
                    .iter()
                    .map(|v| v.label.as_ref())
                    .collect::<Vec<&str>>()
                    .join(" "),
            )
            .w_full()
            .text_size(rems(0.6875))
            .text_color(c.muted_fg)
            .when(!narrow, |v| {
                v.pl(rems(LABEL_WIDTH + ROW_GAP)).pr(rems(VALUE_WIDTH + ROW_GAP))
            })
            .child(self.scale());
        v_flex()
            .w_full()
            .gap_1p5()
            .py_2()
            .child(
                div()
                    .id("report-chart")
                    .role(Role::Group)
                    .aria_label(self.title.clone())
                    .text_size(rems(0.8125))
                    .line_height(rems(1.375))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .when(!self.legend.is_empty(), |v| v.child(self.legend_view(c)))
            .children(
                self.bars
                    .iter()
                    .enumerate()
                    .map(|(i, b)| b.render(i, (c, narrow))),
            )
            .child(ticks)
    }

    fn scale(&self) -> Div {
        let last = self.ticks.len() - 1;
        let marks = self.ticks.iter().enumerate().map(|(i, tick)| {
            let at = tick.position.unwrap_or(i as f32 / last as f32);
            div()
                .absolute()
                .top_0()
                .whitespace_nowrap()
                .when(i == 0, |v| v.left_0())
                .when(i == last, |v| v.right_0())
                .when(i != 0 && i != last, |v| v.left(relative(at)).ml(rems(-0.625)))
                .child(tick.label.clone())
        });
        div().w_full().relative().h(rems(1.25)).children(marks)
    }

    fn legend_view(&self, c: Colors) -> Div {
        h_flex()
            .w_full()
            .flex_wrap()
            .gap_x_4()
            .gap_y_1()
            .pb_1()
            .text_xs()
            .line_height(rems(1.25))
            .text_color(c.muted_fg)
            .children(self.legend.iter().map(|(label, color)| {
                h_flex()
                    .gap_1p5()
                    .child(div().size(rems(BAR_HEIGHT)).rounded_sm().bg(*color))
                    .child(label.clone())
            }))
    }
}

impl Segment {
    fn parse(node: &Handle, styles: &Hints) -> Option<Self> {
        let style = inline_style(node)?;
        let left = Measure::parse(property(&style, "left")?)?;
        let width = Measure::parse(property(&style, "width")?)?;
        let color = bar_color(node, styles, &style)?;
        let minimum = property(&style, "min-width")
            .and_then(|n| n.strip_suffix("px")?.parse::<f32>().ok())
            .filter(|x| x.is_finite() && (0.0..=MAX_BAR_WIDTH_HINT).contains(x))
            .unwrap_or(MIN_BAR_WIDTH);
        Some(Self {
            left,
            width,
            color,
            minimum,
        })
    }

    fn paint(self, area: Bounds<Pixels>, w: &mut Window) {
        let scale = f32::from(w.rem_size()) / 16.;
        let total = area.size.width;
        let x = self.left.pixels(total, scale).clamp(px(0.), total);
        let width = self
            .width
            .pixels(total, scale)
            .max(px(self.minimum * scale))
            .min(total - x);
        if width > px(0.) {
            let rect = Bounds::new(
                point(area.left() + x, area.top() + px(4. * scale)),
                size(width, w.rem_size() * BAR_HEIGHT),
            );
            w.paint_quad(fill(rect, self.color).corner_radii(px(3. * scale)));
        }
    }
}

impl Bar {
    fn parse(label: SharedString, parts: &[Handle], styles: &Hints) -> Option<Self> {
        let (segment, rest) = parts.split_first()?;
        if !class(segment).split_ascii_whitespace().any(|s| s == "rng-seg") || !elements(segment)?.is_empty()
        {
            return None;
        }
        let value = match rest {
            [] => SharedString::default(),
            [marker]
                if class(marker) == "rng-dot" && property(&inline_style(marker)?, "opacity") == Some("0") =>
            {
                SharedString::default()
            }
            [caption] => label_text(caption)?,
            _ => return None,
        };
        let segment = Segment::parse(segment, styles);
        if segment.is_none() && value.is_empty() {
            return None;
        }
        Some(Self {
            label,
            value,
            segment,
        })
    }

    fn track(&self, c: Colors, narrow: bool) -> Div {
        let segment = self.segment;
        div()
            .relative()
            .min_w_0()
            .h(rems(1.25))
            .border_b_1()
            .border_color(c.border)
            .overflow_hidden()
            .when(narrow, |v| v.w_full())
            .when(!narrow, |v| v.flex_1())
            .when_some(segment, |v, bar| {
                v.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), w, _| {
                            bar.paint(bounds, w);
                        },
                    )
                    .size_full(),
                )
            })
    }

    fn render(&self, index: usize, (c, narrow): (Colors, bool)) -> Stateful<Div> {
        let label = div()
            .min_w_0()
            .text_size(rems(0.78125))
            .line_height(rems(1.125))
            .when(narrow, |v| v.flex_1())
            .when(!narrow, |v| v.w(rems(LABEL_WIDTH)).flex_shrink_0().text_right())
            .child(SelectableText::new("bar-label", self.label.clone()).in_paint_order());
        let value = div()
            .flex_shrink_0()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(c.foreground)
            .child(SelectableText::new("bar-value", self.value.clone()).in_paint_order());
        let track = self.track(c, narrow);
        let row = if narrow {
            v_flex()
                .child(h_flex().w_full().gap_2().child(label).child(value))
                .child(track)
        } else {
            h_flex()
                .gap(rems(ROW_GAP))
                .child(label)
                .child(track)
                .child(div().w(rems(VALUE_WIDTH)).text_right().child(value))
        };
        row.id(("report-bar", index))
            .role(Role::Group)
            .aria_label(format!("{} {}", self.label, self.value))
            .w_full()
            .min_w_0()
            .text_color(c.foreground.opacity(0.82))
    }
}
