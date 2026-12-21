use super::*;
impl Workspace {
    pub(super) fn channel_card(&self, (v,cards):(&Value,&Cards), cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let delete = v["action"] == "delete_channel";
        let known = delete || v["action"] == "delete_credential";
        let title = if delete {
            "确认删除此消息渠道？"
        } else {
            "确认删除此渠道凭证？"
        };
        let desc = if delete {
            format!(
                "同时会删除 {} 条本地关联记录，此操作无法撤销。",
                v["local_record_count"].as_u64().unwrap_or(0)
            )
        } else {
            "渠道会保留，但在添加新凭证前可能无法继续工作。".to_owned()
        };
        let mut details = v_flex().mt_3().gap_1().text_xs();
        for (k, val) in [
            ("渠道", v["channel_name"].as_str().unwrap_or("")),
            ("类型", v["channel_type"].as_str().unwrap_or("")),
            (
                "状态",
                if v["enabled"] == true {
                    "已启用"
                } else {
                    "未启用"
                },
            ),
        ] {
            details = details.child(
                h_flex()
                    .gap_3()
                    .child(div().text_color(c.muted_fg).child(text(k)))
                    .child(div().truncate().child(text(val.to_owned()))),
            );
        }
        let info = v_flex()
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(title)),
            )
            .child(
                div()
                    .mt(px(2.))
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(text(desc)),
            )
            .child(details);
        let header = h_flex()
            .items_start()
            .gap(px(10.))
            .child(
                h_flex()
                    .size(px(32.))
                    .rounded(px(10.))
                    .justify_center()
                    .bg(c.danger().opacity(0.1))
                    .text_color(c.danger())
                    .child(glyph(if delete { "trash" } else { "key" }, 16.)),
            )
            .child(info);
        let mut actions = h_flex().mt_3().flex_wrap().justify_end().gap_2().when(
            cards.channel.failed,
            |r| {
                r.child(
                    div()
                        .mr_auto()
                        .text_xs()
                        .text_color(c.danger())
                        .child(text("提交失败，请重试。")),
                )
            },
        );
        for (label, confirm) in [("取消", false), ("确认删除", true)] {
            let target=cards.target.clone();
            let id = v["confirmation_id"].as_str().unwrap_or_default().to_owned();
            actions = actions.child(
                button(label, label, c)
                    .rounded_full()
                    .border_1()
                    .border_color(c.border)
                    .when(confirm, |b| {
                        b.bg(c.danger().opacity(0.1))
                            .text_color(c.danger())
                            .border_color(transparent_black())
                            .hover(move |b| b.bg(c.danger().opacity(0.2)))
                    })
                    .disabled(cards.channel.sending.is_some() || !known || id.is_empty())
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.send_reply((target.clone(),&id), Reply::Channel(confirm), cx)
                    })),
            );
        }
        v_flex().w_full().items_center().child(
            div().w_full().max_w(px(896.)).px_4().child(
                v_flex()
                    .id("channel-confirm")
                    .role(Role::AlertDialog)
                    .aria_label(title)
                    .mb_2()
                    .p_3()
                    .rounded(px(10.))
                    .bg(c.panel)
                    .border_1()
                    .border_color(c.danger().opacity(0.3))
                    .shadow_lg()
                    .child(header)
                    .child(actions),
            ),
        )
    }
}
