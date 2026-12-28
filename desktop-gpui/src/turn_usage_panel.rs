use super::*;
pub(super) fn usage_button(usage: Usage, c: Colors) -> Popover {
    let label = usage.points(true);
    let trigger = Trigger::new("turn-points")
        .ghost()
        .accessibility_label("点数")
        .tooltip("用量详情")
        .h(px(28.))
        .px_1()
        .text_xs()
        .label(label.clone())
        .icon(IconName::Gem);
    Popover::new("turn-usage")
        .anchor(Anchor::BottomRight)
        .offset(px(8.))
        .trigger(trigger)
        .w(px(288.))
        .p_4()
        .rounded(px(14.))
        .content(move |_, _, cx| {
            let popup = cx.weak_entity();
            let close = action("关闭详情", IconName::X, c).on_click(move |_, w, cx| {
                let _ = popup.update(cx, |state, cx| state.dismiss(w, cx));
            });
            panel(&usage, &label, (close, c))
        })
}

fn panel(usage: &Usage, label: &str, (close, c): (Button, Colors)) -> Div {
    let mut panel = v_flex()
        .w_full()
        .gap_3()
        .text_xs()
        .child(
            h_flex()
                .justify_between()
                .child(div().text_sm().child("用量详情"))
                .child(close),
        )
        .child("点数")
        .child(div().text_size(px(22.)).child(label.to_owned()))
        .child(div().text_color(c.muted_fg).child(usage.points_hint()));
    let breakdown = usage.breakdown();
    if !breakdown.is_empty() {
        panel = panel.child("消费明细");
    }
    for (purpose, amount) in breakdown {
        panel = panel.child(h_flex().justify_between().child(purpose).child(amount));
    }
    panel = panel.child(
        h_flex()
            .pt_3()
            .border_t_1()
            .border_color(c.border)
            .justify_between()
            .child("Token 明细")
            .child("tokens"),
    );
    token_details(panel, usage)
}

fn token_details(mut panel: Div, usage: &Usage) -> Div {
    for (index, (name, value)) in [
        ("输入", usage.input_tokens),
        ("输出", usage.output_tokens),
        ("缓存读取", usage.cache_read_input_tokens),
        ("缓存写入", usage.cache_creation_input_tokens),
    ]
    .into_iter()
    .enumerate()
    {
        if value > 0 || index == 0 {
            panel = panel.child(h_flex().justify_between().child(name).child(grouped(value)));
        }
    }
    panel
}
fn grouped(n: u64) -> String {
    let text = n.to_string();
    let mut result = String::new();
    for (index, ch) in text.chars().enumerate() {
        if index > 0 && (text.len() - index) % 3 == 0 {
            result.push(',');
        }
        result.push(ch);
    }
    result
}
