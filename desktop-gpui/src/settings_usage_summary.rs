use super::*;
impl Usage {
    pub(super) fn summary(&self, value: &Value, daily: bool, cx: &App) -> Div {
        let c = Colors::get(cx);
        let total = if daily { value } else { &value["total"] };
        let tokens = if daily {
            &value["total"]
        } else {
            &value["totalTokens"]
        };
        let sessions = if daily {
            &value["sessions"]
        } else {
            &value["sessionCount"]
        };
        let fields = [
            (
                label(&["cards", "pointsUsed"]),
                points(&value["totalPoints"]),
                label(&["cards", "pointsUsedHint"]),
            ),
            (
                label(&["cards", "totalTokens"]),
                count(tokens),
                label(&["cards", "totalTokensHint"])
                    .replace("{input}", &count(&total["input"]))
                    .replace("{output}", &count(&total["output"])),
            ),
            (
                label(&["cards", "sessions"]),
                requests(sessions),
                if daily {
                    value["date"].as_str().unwrap_or_default().into()
                } else {
                    label(&["cards", "sessionsHint"]).replace(
                        "{average}",
                        &format!("{:.1}", number(sessions) / self.days as f64),
                    )
                },
            ),
            (
                label(&["cards", "cacheHitRate"]),
                format!("{:.1}%", number(&value["cacheHitRate"]) * 100.),
                label(&["cards", "cacheHitRateHint"])
                    .replace("{tokens}", &count(&total["cacheRead"])),
            ),
        ];
        div()
            .grid()
            .grid_cols(if self.content_width >= 672. { 4 } else { 2 })
            .gap_x_5()
            .when(!daily, |v| v.border_y_1().border_color(c.border))
            .children(fields.into_iter().map(|(name, value, hint)| {
                v_flex()
                    .min_w_0()
                    .py_3()
                    .pr_3()
                    .child(
                        form::status(&name, false, cx)
                            .text_xs()
                            .line_height(rems(1.)),
                    )
                    .child(
                        div()
                            .mt_2()
                            .text_xl()
                            .line_height(rems(1.75))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(value),
                    )
                    .child(
                        form::status(&hint, false, cx)
                            .mt_1()
                            .text_xs()
                            .line_height(rems(1.)),
                    )
            }))
    }
    pub(super) fn models(&self, cx: &App) -> Div {
        let c = Colors::get(cx);
        let mut values: Vec<_> = self.stats["modelRows"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        values.sort_by(|a, b| number(&b["totalPoints"]).total_cmp(&number(&a["totalPoints"])));
        let max = values
            .iter()
            .map(|r| number(&r["totalPoints"]))
            .fold(1., f64::max);
        let rows = values.into_iter().map(|r| {
            let title = r["modelDisplayName"]
                .as_str()
                .or_else(|| r["modelAlias"].as_str())
                .unwrap_or("自动");
            let bar = h_flex()
                .h(rems(0.375))
                .min_w_0()
                .flex_1()
                .rounded_sm()
                .bg(c.muted)
                .child(
                    div()
                        .h_full()
                        .w(relative((number(&r["totalPoints"]) / max) as f32))
                        .rounded_sm()
                        .bg(rgb(0x14b8a6)),
                );
            v_flex()
                .gap_1p5()
                .text_xs()
                .line_height(rems(1.))
                .child(
                    h_flex()
                        .gap_4()
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .font_weight(FontWeight::MEDIUM)
                                .child(title.to_owned()),
                        )
                        .when(self.content_width >= 576., |v| v.child(bar))
                        .child(
                            div()
                                .text_right()
                                .font_weight(FontWeight::MEDIUM)
                                .child(points(&r["totalPoints"])),
                        ),
                )
                .child(
                    h_flex()
                        .justify_between()
                        .text_color(c.muted_fg)
                        .child(format!("{} Token", count(&r["total"])))
                        .child(format!(
                            "{} {}",
                            requests(&r["sessions"]),
                            label(&["table", "sessions"])
                        )),
                )
        });
        v_flex()
            .gap_3()
            .border_t_1()
            .border_color(c.border)
            .pt_5()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label(&["model", "title"])),
                    )
                    .child(
                        form::status(&label(&["table", "points"]), false, cx)
                            .text_xs()
                            .line_height(rems(1.)),
                    ),
            )
            .children(rows)
    }
}
