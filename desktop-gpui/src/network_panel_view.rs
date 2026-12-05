use super::*;
use crate::appearance::Colors;
use gpui_kit::{
    base::Button,
    component::{h_flex, v_flex, ActiveTheme},
    prelude::FluentBuilder,
};
fn rate(n: f64) -> String {
    if n >= 10. {
        format!("{n:.1}")
    } else {
        format!("{n:.2}")
    }
}
impl Workspace {
    pub(crate) fn network_card(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let net = &self.network;
        let text = match &net.traffic {
            Some(Ok(v)) => format!("↓ {}  ↑ {} Mbps", rate(v.down), rate(v.up)),
            Some(Err(_)) => "网速不可用".into(),
            None => "采样中…".into(),
        };
        let traffic = v_flex()
            .gap_1()
            .child(div().text_xs().text_color(c.muted_fg).child("实时上下行"))
            .child(
                div()
                    .id("network-throughput")
                    .role(Role::Status)
                    .aria_label(text.clone())
                    .child(text),
            )
            .children(net.traffic.as_ref().map(|r| match r {
                Ok(v) => div().text_xs().text_color(c.muted_fg).child(v.name.clone()),
                Err(e) => div().text_xs().text_color(c.danger()).child(e.clone()),
            }));
        let mut probes = v_flex()
            .gap_2()
            .child(div().text_xs().text_color(c.muted_fg).child("主动测速"));
        for (index, (_, label)) in KINDS.iter().enumerate() {
            let result = if index == 0 {
                net.latency
                    .as_ref()
                    .map(|r| r.as_ref().map(|n| format!("{n} ms")))
            } else {
                net.speeds[index - 1]
                    .as_ref()
                    .map(|r| r.as_ref().map(|n| format!("{} Mbps", rate(*n))))
            };
            let value = if net.stage == Some(index) {
                "测量中…".into()
            } else {
                match &result {
                    Some(Ok(v)) => v.clone(),
                    Some(Err(_)) => "失败".into(),
                    None => "—".into(),
                }
            };
            probes = probes.child(
                h_flex().justify_between().gap_4().child(*label).child(
                    div()
                        .id(("network-probe", index))
                        .role(Role::Label)
                        .aria_label(format!("{label} {value}"))
                        .child(value),
                ),
            );
            if let Some(Err(e)) = result {
                probes = probes.child(
                    div()
                        .text_xs()
                        .text_color(c.danger())
                        .child(crate::request_error::sanitize(e)),
                );
            }
        }
        let label = net
            .stage
            .map(|i| format!("正在测量{}…", KINDS[i].1))
            .unwrap_or_else(|| "开始测速".into());
        let body=v_flex().gap_4().p_4().text_sm().text_color(cx.theme().popover_foreground)
        .child(v_flex().gap_1().child(div().font_weight(FontWeight::MEDIUM).child("网络诊断"))
            .child(div().text_xs().text_color(c.muted_fg).child("显示当前流量最高的网卡接口，包含该接口上所有应用的流量。")))
        .child(traffic).child(probes)
        .child(div().text_xs().line_height(rems(1.125)).text_color(c.muted_fg).child("测速节点：SpeedTest.cn 国内节点。下载约 1 MB，上传约 256 KB，每项最多等待 8 秒。"))
        .child(Button::new("network-speed-test").accessibility_label(label.clone()).disabled(net.busy()).h(rems(2.25)).w_full()
            .flex().items_center().justify_center().rounded(rems(0.625)).bg(c.primary).text_color(cx.theme().primary_foreground)
            .when(net.busy(),|b|b.opacity(0.6)).child(label).on_click(cx.listener(|s,_,_,cx|s.measure_network(cx))));
        div()
            .w((w.rem_size() * 20.).min(w.viewport_size().width - w.rem_size() * 1.5))
            .bg(cx.theme().popover)
            .rounded(rems(0.625))
            .shadow_lg()
            .border_1()
            .border_color(c.border)
            .child(
                div()
                    .id("network-diagnostics-panel")
                    .role(Role::Group)
                    .aria_label("网络诊断")
                    .max_h((w.viewport_size().height * 0.8).min(w.rem_size() * 36.))
                    .overflow_y_scroll()
                    .child(body),
            )
    }
}
