use super::*;
#[path = "settings_channel_menu.rs"]
mod menu;
impl Channels {
    pub(super) fn connected(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let rows: Vec<_> = self.channels.iter().filter(|row| !draft(row)).collect();
        if rows.is_empty() {
            return div()
                .border_y_1()
                .border_color(c.border)
                .py_12()
                .text_center()
                .text_sm()
                .text_color(c.muted_fg)
                .child(label(&["market", "noConnected"]));
        }
        v_flex()
            .border_y_1()
            .border_color(c.border)
            .children(rows.into_iter().map(|row| self.connected_row(row, w, cx)))
    }
    fn connected_row(&self, row: &Value, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let id = row["id"].as_i64().unwrap_or_default();
        let kind = row["channel_type"].as_str().unwrap_or_default();
        let status = self
            .statuses
            .iter()
            .find(|value| value["channel_id"] == id)
            .and_then(|value| value["status"].as_str())
            .unwrap_or("disconnected");
        let report = self
            .readiness
            .iter()
            .find(|value| value["channelId"] == id)
            .unwrap_or(&Value::Null);
        let mut badges = h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .line_height(rems(1.25))
                    .font_weight(FontWeight::MEDIUM)
                    .child(text_value(row, "name")),
            )
            .child(badge(&type_label(kind), cx))
            .child(status_dot(status, w, cx));
        if kind == "wecom_agent" {
            badges = badges.child(badge(
                &label(&[
                    "market",
                    if report["callbackVerified"] == true {
                        "callbackVerified"
                    } else {
                        "callbackPending"
                    },
                ]),
                cx,
            ));
        }
        if report["inboundVerified"] == true {
            badges = badges.child(badge(&label(&["market", "inboundVerified"]), cx));
        }
        let error = self.operation_errors.get(&id).map(String::as_str)
            .or_else(|| report["lastError"].as_str())
            .or_else(|| row["last_error"].as_str())
            .unwrap_or_default();
        let meta = h_flex()
            .mt_1()
            .flex_wrap()
            .gap_x_3()
            .gap_y_1()
            .text_xs()
            .line_height(rems(1.))
            .text_color(c.muted_fg)
            .child(label(&["market", "status", status]))
            .when(row["daily_report_enabled"] == true, |v| {
                v.child(format!(
                    "{}: {}",
                    label(&["dailyReport"]),
                    row["daily_report_time"].as_str().unwrap_or("18:00")
                ))
            })
            .when(!error.is_empty(), |v| {
                v.child(
                    div()
                        .truncate()
                        .text_color(c.danger())
                        .child(error.to_owned()),
                )
            });
        let info = v_flex()
            .flex_1()
            .min_w_0()
            .child(badges)
            .child(meta)
            .when(kind == "wecom_ai_bot", |v| {
                v.child(self.group_reply(row, cx))
            });
        let connected = status == "connected";
        let busy = self.busy.contains(&id);
        let channel = row.clone();
        let connection = row.clone();
        let diagnose = row.clone();
        let controls = h_flex()
            .flex_shrink_0()
            .justify_end()
            .gap_1p5()
            .child(
                Switch::new(SharedString::from(format!("channel-enabled-{id}")))
                    .checked(row["enabled"] == true)
                    .accessibility_label(label(&["market", "toggleChannel"]))
                    .disabled(busy)
                    .on_click(cx.listener(move |s, value: &bool, w, cx| {
                        s.run(
                            channel.clone(),
                            ("update_chat_channel", json!({"id":id,"enabled":value})),
                            w,
                            cx,
                        )
                    })),
            )
            .child(
                Button::new(SharedString::from(format!("channel-connect-{id}")))
                    .outline()
                    .size_8()
                    .rounded(px(26.))
                    .icon(if connected {
                        IconName::Square
                    } else {
                        IconName::Play
                    })
                    .accessibility_label(label(&[if connected { "disconnect" } else { "connect" }]))
                    .disabled(busy || row["enabled"] != true)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.run(
                            connection.clone(),
                            (
                                if connected {
                                    "disconnect_chat_channel"
                                } else {
                                    "connect_chat_channel"
                                },
                                json!({"id":id}),
                            ),
                            w,
                            cx,
                        )
                    })),
            )
            .child(
                Button::new(SharedString::from(format!("channel-quick-check-{id}")))
                    .outline()
                    .size_8()
                    .rounded(px(26.))
                    .icon(IconName::Activity)
                    .accessibility_label(label(&["quickCheck"]))
                    .disabled(busy || row["enabled"] != true)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.run(
                            diagnose.clone(),
                            ("quick_check_chat_channel", json!({"id":id})),
                            w,
                            cx,
                        )
                    })),
            )
            .child(self.more_menu(row, connected, cx));
        let width = f32::from(w.viewport_size().width)
            - if w.viewport_size().width >= px(768.) {
                248.
            } else {
                40.
            };
        div()
            .flex()
            .gap_3()
            .py_3()
            .border_b_1()
            .border_color(c.border)
            .when(width < 640., |v| v.flex_col())
            .when(width >= 640., |v| v.items_center())
            .child(info)
            .children(self.notifications.get(&id).cloned())
            .child(controls)
    }
    fn group_reply(&self, row: &Value, cx: &Context<Self>) -> Div {
        let id = row["id"].as_i64().unwrap_or_default();
        let parsed = row["config_json"]
            .as_str()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .filter(Value::is_object);
        let mut control = h_flex().gap_2().child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .child(label(&["groupAutoReply"])),
        );
        if let Some(parsed) = parsed {
            let enabled = parsed["group_auto_reply_enabled"].as_bool().unwrap_or(true);
            let channel = row.clone();
            control=control.child(Switch::new(SharedString::from(format!("group-reply-{id}"))).checked(enabled).disabled(self.busy.contains(&id)).accessibility_label(label(&["groupAutoReply"]))
                .on_click(cx.listener(move|s,value:&bool,w,cx|s.run(channel.clone(),("update_chat_channel",json!({"id":id,"configPatchJson":json!({"groupAutoReplyEnabled":value}).to_string()})),w,cx))));
        } else {
            control = control.child(form::status(&label(&["loadFailed"]), true, cx).text_xs());
        }
        v_flex()
            .mt_2()
            .gap_1()
            .child(control)
            .child(form::status(&label(&["groupAutoReplyHint"]), false, cx).text_xs())
    }
}
fn badge(text: &str, cx: &App) -> Div {
    let c = Colors::get(cx);
    div()
        .px_2()
        .rounded_full()
        .border_1()
        .border_color(c.border)
        .text_size(rems(0.625))
        .line_height(rems(1.25))
        .child(text.to_owned())
}
fn status_dot(status: &str, w: &Window, cx: &App) -> AnyElement {
    let color = match status {
        "connected" => rgb(0x22c55e).into(),
        "connecting" => rgb(0xf59e0b).into(),
        "error" => Colors::get(cx).danger(),
        _ => Colors::get(cx).muted_fg.opacity(0.4),
    };
    let dot = div().size_2().rounded_full().bg(color);
    if status == "connecting" && w.is_visible() && !cx.reduce_motion() {
        dot.with_animation(
            "channel-connect-pulse",
            Animation::new(Duration::from_secs(2)).repeat(),
            |dot, t| dot.opacity(0.5 + 0.5 * (std::f32::consts::TAU * t).cos().abs()),
        )
        .into_any_element()
    } else {
        dot.into_any_element()
    }
}
