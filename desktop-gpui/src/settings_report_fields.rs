use super::*;
use gpui_kit::component::{date_picker::DatePicker, Icon};
impl Report {
    pub(super) fn date_field(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut view = v_flex()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .line_height(rems(1.25))
                    .font_weight(FontWeight::MEDIUM)
                    .child(label(&["LogReport", "date"])),
            )
            .child(
                DatePicker::new(&self.date)
                    .w(rems(13.))
                    .h_9()
                    .rounded(px(26.))
                    .disabled(self.busy),
            );
        if !self.context.is_null() {
            let count = self.context["sourceFiles"].as_array().map_or(0, Vec::len);
            view = view.child(
                v_flex()
                    .gap_1()
                    .text_xs()
                    .line_height(rems(1.))
                    .text_color(c.muted_fg)
                    .child(
                        label(&[
                            "LogReport",
                            if count == 0 { "noLogs" } else { "sourceFiles" },
                        ])
                        .replace("{count}", &count.to_string()),
                    )
                    .child(
                        self.context["logsDir"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned(),
                    ),
            );
        }
        view
    }
    pub(super) fn screenshots(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut grid = div().grid().grid_cols(4).gap_2();
        for (i, image) in self.images.iter().enumerate() {
            grid = grid.child(
                div()
                    .relative()
                    .h(rems(5.625))
                    .min_w_0()
                    .rounded_md()
                    .overflow_hidden()
                    .border_1()
                    .border_color(c.border)
                    .bg(c.muted.opacity(0.3))
                    .child(
                        img(image.render.clone())
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(
                        Button::new(("remove-report-image", i))
                            .secondary()
                            .absolute()
                            .top_1()
                            .right_1()
                            .size_6()
                            .rounded(px(26.))
                            .icon(IconName::X)
                            .accessibility_label(label(&["LogReport", "removeScreenshot"]))
                            .tooltip(label(&["LogReport", "removeScreenshot"]))
                            .disabled(self.busy)
                            .on_click(cx.listener(move |s, _, _, cx| {
                                if i < s.images.len() {
                                    cx.drop_image(s.images.remove(i).render, None);
                                }
                                cx.notify();
                            })),
                    ),
            );
        }
        grid = grid.child(
            Button::new("add-report-screenshots")
                .outline()
                .h(rems(5.625))
                .w_full()
                .rounded(px(26.))
                .icon(IconName::ImagePlus)
                .accessibility_label(label(&["LogReport", "addScreenshot"]))
                .tooltip(label(&["LogReport", "addScreenshot"]))
                .disabled(self.busy || self.images.len() >= MAX_IMAGES)
                .on_click(cx.listener(|s, _, _, cx| s.pick(cx))),
        );
        let drop =
            cx.listener(|s, paths: &ExternalPaths, _, cx| s.add_paths(paths.paths().to_vec(), cx));
        v_flex()
            .on_drop(drop)
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .line_height(rems(1.25))
                    .font_weight(FontWeight::MEDIUM)
                    .child(label(&["LogReport", "screenshots"])),
            )
            .child(grid)
    }
    pub(super) fn success_view(&self, cx: &Context<Self>) -> Div {
        let location = self.result["fileUrl"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let date = self.result["date"].as_str().unwrap_or_default();
        let copy = format!("{date}\n{location}");
        v_flex()
            .gap_4()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Icon::from(IconName::CircleCheck)
                            .size_5()
                            .text_color(rgb(0x059669)),
                    )
                    .child(label(&["LogReport", "success"])),
            )
            .child(form::status(
                &label(&["LogReport", "result"])
                    .replace("{date}", date)
                    .replace("{count}", &self.result["logRecords"].to_string()),
                false,
                cx,
            ))
            .when(
                self.result["skippedRecords"].as_u64().unwrap_or(0) > 0,
                |v| {
                    v.child(form::status(
                        &label(&["LogReport", "skipped"])
                            .replace("{count}", &self.result["skippedRecords"].to_string()),
                        false,
                        cx,
                    ))
                },
            )
            .child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .text_xs()
                            .line_height(rems(1.))
                            .child(location),
                    )
                    .child(
                        Button::new("copy-report-location")
                            .outline()
                            .size_9()
                            .rounded(px(26.))
                            .icon(IconName::Copy)
                            .accessibility_label(label(&["LogReport", "copyReport"]))
                            .tooltip(label(&["LogReport", "copyReport"]))
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                            }),
                    ),
            )
    }
}
