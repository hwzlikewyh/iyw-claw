use super::*;
use gpui_kit::component::Icon;

impl Usage {
    pub(super) fn daily(&self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut header = h_flex()
            .border_b_1()
            .border_color(c.border)
            .text_xs()
            .line_height(rems(1.))
            .text_color(c.muted_fg)
            .child(cell(label(&["table", "date"]), true, true))
            .child(cell(label(&["table", "points"]), false, true))
            .child(cell("Token".into(), false, true));
        if self.content_width >= 672. {
            for key in ["input", "output", "cacheRead"] {
                header = header.child(cell(label(&["table", key]), false, true));
            }
        }
        if self.content_width >= 512. {
            header = header.child(cell(label(&["table", "sessions"]), false, true));
        }
        header = header.child(div().w_8());
        let mut rows = v_flex().child(header);
        for (index, row) in self.rows.iter().enumerate().rev() {
            rows = rows.child(self.daily_row((index, row), w, cx));
            if self
                .expanded
                .contains(row["date"].as_str().unwrap_or_default())
            {
                rows = rows.child(self.day_details(row, cx));
            }
        }
        v_flex()
            .gap_3()
            .child(
                div()
                    .text_sm()
                    .line_height(rems(1.25))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label(&["daily", "records"])),
            )
            .child(rows)
    }
    fn daily_row(&self, (index, row): (usize, &Value), w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let date = row["date"].as_str().unwrap_or_default().to_owned();
        let expanded = self.expanded.contains(&date);
        let angle = crate::control_motion::arrow(SharedString::from(format!("usage-day:{date}")), expanded, w, cx);
        let mut line = h_flex()
            .id(("daily-line", index))
            .border_b_1()
            .border_color(c.border.opacity(0.6))
            .hover(move |s| s.bg(c.muted.opacity(0.25)))
            .text_xs()
            .line_height(rems(1.))
            .child(
                cell(date.get(5..).unwrap_or_default().into(), true, false)
                    .font_weight(FontWeight::MEDIUM),
            )
            .child(cell(points(&row["totalPoints"]), false, false).font_weight(FontWeight::MEDIUM))
            .child(cell(count(&row["total"]), false, false));
        if self.content_width >= 672. {
            for key in ["input", "output", "cacheRead"] {
                line = line.child(cell(count(&row[key]), false, false).text_color(c.muted_fg));
            }
        }
        if self.content_width >= 512. {
            line = line.child(cell(requests(&row["sessions"]), false, false).text_color(c.muted_fg));
        }
        let hint = label(&["daily", "details"]).replace("{date}", &date);
        line.child(
            gpui_kit::base::Button::new(("usage-daily", index))
                .size_8()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .accessibility_label(hint.clone())
                .aria_expanded(expanded)
                .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
                .focus_visible(move |v| v.bg(c.muted).text_color(c.primary_text()))
                .text_color(c.muted_fg)
                .hover(move |s| s.bg(c.muted))
                .child(Icon::from(IconName::ChevronDown).size_4().transform(
                    Transformation::rotate(percentage(angle)),
                ))
                .on_click(cx.listener(move |s, _, _, cx| {
                    if !s.expanded.remove(&date) {
                        s.expanded.insert(date.clone());
                    }
                    cx.notify();
                })),
        )
    }
    fn day_details(&self, row: &Value, cx: &App) -> Div {
        let c = Colors::get(cx);
        let fields = [
            ("input", count(&row["input"])),
            ("output", count(&row["output"])),
            ("cacheRead", count(&row["cacheRead"])),
            ("cacheWrite", count(&row["cacheWrite"])),
            ("sessions", requests(&row["sessions"])),
            (
                "cacheHitRate",
                format!("{:.1}%", number(&row["cacheHitRate"]) * 100.),
            ),
        ];
        div()
            .mb_2()
            .grid()
            .grid_cols(if self.content_width >= 512. { 3 } else { 2 })
            .gap_x_5()
            .gap_y_3()
            .p_3()
            .bg(c.muted.opacity(0.3))
            .text_xs()
            .line_height(rems(1.))
            .children(fields.into_iter().map(|(key, value)| {
                v_flex()
                    .gap_1()
                    .child(
                        form::status(&label(&["table", key]), false, cx)
                            .text_xs()
                            .line_height(rems(1.)),
                    )
                    .child(value)
            }))
    }
}
fn cell(value: String, first: bool, header: bool) -> Div {
    div()
        .min_w_0()
        .flex_1()
        .px_2()
        .when(first, |v| v.pl_0())
        .when(!first, |v| v.text_right())
        .when(header, |v| v.py_2())
        .when(!header, |v| v.py_3())
        .child(value)
}
