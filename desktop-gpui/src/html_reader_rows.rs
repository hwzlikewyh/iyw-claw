use super::*;
use gpui_kit::base::SelectableText;

impl dom::Heading {
    pub(super) fn view(&self, c: Colors) -> Stateful<Div> {
        let label = v_flex()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .line_height(rems(2.078125))
                    .text_size(rems(1.1875))
                    .child(SelectableText::new("heading-title", self.title.clone()).in_paint_order()),
            )
            .when(!self.detail.is_empty(), |v| {
                v.child(
                    div()
                        .text_xs()
                        .text_color(c.muted_fg)
                        .child(SelectableText::new("heading-detail", self.detail.clone()).in_paint_order()),
                )
            });
        h_flex()
            .id("reader-heading")
            .role(Role::Heading)
            .aria_label(self.label.clone())
            .w_full()
            .min_w_0()
            .items_start()
            .gap_2p5()
            .border_t_1()
            .border_color(c.border)
            .pt_5()
            .pb_1()
            .when(self.numbered, |v| v.child(self.badge(c)))
            .child(label)
            .when(!self.numbered && !self.badge.is_empty(), |v| {
                v.child(self.badge(c))
            })
    }

    fn badge(&self, c: Colors) -> Div {
        div()
            .mt_1()
            .text_xs()
            .line_height(rems(1.3125))
            .font_weight(FontWeight::SEMIBOLD)
            .px_1p5()
            .rounded_sm()
            .border_1()
            .border_color(c.primary)
            .text_color(c.primary_text())
            .when(self.numbered, |v| v.flex_shrink_0())
            .when(!self.numbered, |v| {
                v.max_w(relative(0.42)).bg(c.primary.opacity(0.06))
            })
            .child(SelectableText::new("heading-marker", self.badge.clone()).in_paint_order())
    }
}

pub(super) fn paragraph(kind: Paragraph, c: Colors, (wide, report): (bool, Option<dom::ReportStyle>)) -> Div {
    let item = div().w_full().min_w_0();
    let secondary = if report.is_some() {
        c.muted_fg
    } else {
        c.foreground.opacity(0.78)
    };
    match kind {
        Paragraph::Title => {
            let (size, line) = report.filter(|_| wide).map_or_else(
                || if wide { (1.8125, 2.575) } else { (1.4375, 2.125) },
                |style| (style.title, style.title * style.leading),
            );
            item.font_weight(FontWeight::BOLD)
                .text_size(rems(size))
                .line_height(rems(line))
        }
        Paragraph::Body => item,
        Paragraph::Subheading(level) => {
            let size = match level {
                2 => 1.1875,
                3 => 0.96875,
                _ => 0.875,
            };
            item.font_weight(FontWeight::BOLD)
                .text_size(rems(size))
                .line_height(rems(size * 1.75))
        }
        Paragraph::Eyebrow | Paragraph::Meta | Paragraph::Note => {
            item.text_xs().line_height(rems(1.3125)).text_color(c.muted_fg)
        }
        Paragraph::Caption => item.text_xs().line_height(rems(1.2)).text_color(secondary).pb_3(),
        Paragraph::Lead | Paragraph::Subtitle => item
            .text_size(rems(0.9375))
            .line_height(rems(1.64))
            .text_color(secondary)
            .when_some(report.filter(|_| matches!(kind, Paragraph::Subtitle)), |v, r| {
                v.max_w(rems(r.subtitle_width))
            }),
        Paragraph::Card => item
            .border_1()
            .border_color(c.border)
            .rounded(rems(0.625))
            .px_5()
            .py_4()
            .bg(c.panel),
        Paragraph::Callout => callout(item, c),
    }
}

fn callout(item: Div, c: Colors) -> Div {
    item.border_1()
        .border_color(c.border)
        .relative()
        .child(div().absolute().top_0().bottom_0().left_0().w_1().bg(c.primary))
        .rounded_r(rems(0.5))
        .px(rems(1.125))
        .py(rems(0.875))
        .bg(c.panel)
        .text_size(rems(0.84375))
}

impl Reading {
    pub(in crate::html_document::reader::sections) fn row_gap(&self, index: usize) -> Pixels {
        let wide = self.layout.wide;
        let rem = self.layout.rem;
        if index == 0 {
            let top = self.report.map_or(2., |r| r.top);
            return rem * if wide { top } else { 1.25 };
        }
        if wide && matches!(self.parts[index - 1], Part::Styled(_, Paragraph::Subtitle)) {
            return rem * self.report.map_or(1., |r| r.subtitle_gap);
        }
        let space = match &self.parts[index] {
            Part::HeaderRule if self.cover.is_some_and(|cover| index < cover.end) => 1.625,
            Part::HeaderRule => self.report.map_or(1., |r| r.header_end),
            Part::Heading(..) if wide => self.report.map_or(1.5, |r| r.section_gap),
            Part::Heading(..) => 1.5,
            Part::Styled(_, Paragraph::Subheading(3)) => 1.75,
            Part::Styled(_, Paragraph::Subheading(_)) => 1.375,
            Part::Styled(_, Paragraph::Title | Paragraph::Meta | Paragraph::Subtitle | Paragraph::Lead) => {
                0.875
            }
            Part::Styled(_, Paragraph::Callout | Paragraph::Card) | Part::Fields(_) => 1.125,
            Part::Table(..) => 1.,
            Part::Pictures(_) => {
                if wide {
                    2.
                } else {
                    1.
                }
            }
            _ => ROW_GAP,
        };
        rem * space
    }

    pub(super) fn picture_row(&self, items: &[Picture], w: &Window, c: Colors) -> Div {
        let columns = self.layout.gallery_columns(items.len());
        let gap = if columns == 2 { rems(1.) } else { rems(0.875) };
        div()
            .grid()
            .w_full()
            .min_w_0()
            .grid_cols(columns as u16)
            .gap(gap)
            .children(items.iter().enumerate().map(|(i, picture)| {
                v_flex()
                    .id(("reader-figure", i))
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .when(picture.card, |v| {
                        v.border_1()
                            .border_color(c.border)
                            .bg(c.panel)
                            .rounded(rems(0.5))
                            .overflow_hidden()
                    })
                    .child(picture.element(w, (c, &self.thumbnails)))
                    .children(picture.caption.iter().map(|state| {
                        div()
                            .w_full()
                            .min_w_0()
                            .text_xs()
                            .line_height(rems(1.2))
                            .text_color(c.foreground.opacity(0.8))
                            .when(picture.card, |v| v.px_2().pb_2())
                            .child(self.text_part(state))
                    }))
            }))
    }
}
