use super::*;
impl Panel {
    pub(super) fn effectiveness_view(&self, cx: &Context<Self>) -> Div {
        section(cx)
            .child(
                h_flex()
                    .gap_2()
                    .justify_between()
                    .child(
                        Button::new("memory-effectiveness")
                            .ghost()
                            .icon(IconName::ChartColumn)
                            .label(format!(
                                "{} · {}",
                                label(&["effectiveness", "title"]),
                                self.review_summary()
                            ))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.expanded = !s.expanded;
                                cx.notify()
                            })),
                    )
                    .child(self.refresh_button("effectiveness", cx)),
            )
            .when(self.expanded && !self.data.is_null(), |v| {
                v.child(
                    h_flex()
                        .flex_wrap()
                        .gap_x_4()
                        .gap_y_1()
                        .text_xs()
                        .line_height(rems(1.))
                        .text_color(Colors::get(cx).muted_fg)
                        .children(
                            ["deliveries", "reviewed", "used", "irrelevant", "outdated", "unreviewed"].map(
                                |key| {
                                    div().child(format!(
                                        "{}: {}",
                                        label(&["effectiveness", key]),
                                        value(&self.data, key)
                                    ))
                                },
                            ),
                        ),
                )
            })
            .when(self.expanded, |v| {
                v.child(form::status(&label(&["effectiveness", "boundary"]), false, cx).text_xs())
            })
    }
    fn review_summary(&self) -> String {
        if self.busy {
            return "加载中…".into();
        }
        if self.error.is_some() {
            return "加载失败".into();
        }
        let reviewed = self.data["reviewed"].as_u64().unwrap_or(0);
        let used = self.data["used"].as_u64().unwrap_or(0);
        if reviewed == 0 {
            return "暂无评价".into();
        }
        let percent = (used as f64 * 100. / reviewed as f64).round();
        format!("采纳率 {percent}%（{used}/{reviewed}）")
    }
}
