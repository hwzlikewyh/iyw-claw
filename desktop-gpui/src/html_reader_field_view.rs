use super::*;
use gpui_kit::{
    base::SelectableText,
    component::{h_flex, v_flex},
    prelude::FluentBuilder,
};

const VALUE_SIZE: f32 = 1.5625;
const MIN_VALUE_SIZE: f32 = 1.1875;
const METRIC_INSET: f32 = 1.125;

impl Field {
    pub(crate) fn block(index: usize, fields: &[Self], (c, inner, w): (Colors, f32, &Window)) -> AnyElement {
        let group = ("reader-fields", index);
        if fields.first().is_some_and(Field::metric_group) {
            let count = fields.len() as u16;
            let mut cols = count.min(Field::columns(inner));
            if cols > 2 && count % cols == 1 {
                cols -= 1;
            }
            let card = (inner + FIELD_GAP) / f32::from(cols) - FIELD_GAP;
            let space = w.rem_size() * (card - METRIC_INSET * 2.) - px(3.);
            return div()
                .id(group)
                .w_full()
                .min_w_0()
                .grid()
                .grid_cols(cols)
                .gap(rems(FIELD_GAP))
                .children(fields.iter().enumerate().map(|(i, f)| f.metric(i, (c, space, w))))
                .into_any_element();
        }
        v_flex()
            .id(group)
            .w_full()
            .gap_1p5()
            .pl(rems(1.3125))
            .pr(rems(1.125))
            .py(rems(1.0625))
            .rounded_r(rems(0.5))
            .border_1()
            .border_color(c.border)
            .relative()
            .child(div().absolute().top_0().bottom_0().left_0().w_1().bg(c.primary))
            .bg(c.panel)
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
            .line_height(rems(1.3))
            .child(
                field_text(("label", i), &self.label)
                    .w(rems(4.75))
                    .text_xs()
                    .flex_shrink_0()
                    .text_color(c.muted_fg),
            )
            .child(
                field_text(("value", i), &self.value)
                    .flex_1()
                    .min_w_0()
                    .text_color(c.muted_fg)
                    .when(self.strong, |v| {
                        v.text_sm()
                            .line_height(rems(1.4))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c.foreground)
                    }),
            )
    }

    fn value_size(&self, space: Pixels, w: &Window) -> f32 {
        let mut font = crate::dialog_controls::font();
        font.weight = FontWeight::BOLD;
        let run = TextRun {
            len: self.value.len(),
            font,
            color: black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let width = w
            .text_system()
            .shape_line(self.value.clone(), w.rem_size() * VALUE_SIZE, &[run], None)
            .width;
        (VALUE_SIZE * (space / width.max(px(1.)))).clamp(MIN_VALUE_SIZE, VALUE_SIZE)
    }

    fn metric(&self, i: usize, (c, space, w): (Colors, Pixels, &Window)) -> Div {
        let ink = self.ink.map_or(c.foreground, |v| {
            super::super::stylesheet::readable(v, c.panel, c.foreground)
        });
        v_flex()
            .w_full()
            .min_w_0()
            .gap_1p5()
            .px(rems(METRIC_INSET))
            .py_4()
            .bg(c.panel)
            .rounded(rems(0.625))
            .border_1()
            .border_color(c.border)
            .text_xs()
            .line_height(rems(LABEL_LINE))
            .text_color(c.muted_fg)
            .when(!self.value_first, |v| {
                v.child(field_text(("label", i), &self.label).min_h(rems(LABEL_LINE)))
            })
            .child(
                field_text(("value", i), &self.value)
                    .text_size(rems(self.value_size(space, w)))
                    .line_height(rems(1.875))
                    .font_weight(FontWeight::BOLD)
                    .text_color(ink),
            )
            .when(self.value_first, |v| {
                v.child(field_text(("label", i), &self.label))
            })
            .children(self.note.iter().map(|note| {
                field_text(("note", i), note)
                    .text_size(rems(0.71875))
                    .line_height(rems(1.078125))
            }))
    }
}

fn field_text(id: (&'static str, usize), value: &SharedString) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(value.clone())
        .child(SelectableText::new("field-text", value.clone()).in_paint_order())
}
