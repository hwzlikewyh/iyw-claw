use super::*;
impl SkillPack {
    pub(super) fn channel_view(&self, cx: &App) -> Div {
        let mut rows = v_flex();
        for channel in &self.channels {
            let status = match string(channel, "status") {
                "ok" => "可用",
                "warn" => "待配置",
                "off" => "未启用",
                _ => "失败",
            };
            rows = rows.child(form::row(
                string(channel, "name"),
                &format!(
                    "{}\n{}",
                    string(channel, "activeBackend"),
                    string(channel, "message")
                ),
                div().text_xs().line_height(rems(1.)).child(status),
                cx,
            ));
        }
        if self.channels.is_empty() {
            rows = rows.child(
                form::status(
                    &label(&["InternetToolsSettings", "channelsEmpty"]),
                    false,
                    cx,
                )
                .p_4(),
            );
        }
        if !self.doctor.is_empty() {
            rows = rows.child(form::status(&self.doctor, false, cx).p_4());
        }
        v_flex()
            .mt_4()
            .child(
                v_flex()
                    .mb_2()
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label(&["InternetToolsSettings", "channelsTitle"])),
                    )
                    .child(
                        form::status(
                            &label(&["InternetToolsSettings", "channelsDescription"]),
                            false,
                            cx,
                        )
                        .text_xs(),
                    ),
            )
            .child(
                div()
                    .id("internet-channel-status")
                    .max_h(rems(13.))
                    .overflow_y_scroll()
                    .border_1()
                    .border_color(Colors::get(cx).border)
                    .child(rows),
            )
    }
}
