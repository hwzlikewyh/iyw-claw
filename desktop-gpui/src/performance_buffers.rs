use super::{data::{bytes, Group, Session, SessionBuffers, Stats}, *};
use gpui_kit::{assets::IconName, component::Icon};

pub(super) fn estimate(group: &Group, stats: &Stats) -> Option<u64> {
    let embedded = stats.embedded_runtimes.get(group.embedded?)?;
    if group.sessions.is_empty() || embedded.session_count as usize != group.sessions.len() {
        return None;
    }
    group.sessions.iter().try_fold(0u64, |total, index| {
        total.checked_add(stats.agent_sessions.get(*index)?.buffers.as_ref()?.total())
    })
}

pub(super) fn group_note(group: &Group, stats: &Stats, c: Colors) -> Div {
    let count = group.sessions.iter().filter(|i| {
        stats.agent_sessions[**i].status == "prompting"
    }).count();
    let host = if group.root == std::process::id() { "主进程" } else { "后台服务" };
    let description = if estimate(group, stats).is_some() {
        "会话缓冲区是估算值，已计入进程内存。共享内存和 CPU 无法按会话拆分。"
    } else {
        "当前版本未提供会话缓冲区统计。多个会话共享的内存和 CPU 只计一次。"
    };
    v_flex().gap_1().py_2p5().px_4().text_xs().line_height(rems(1.2))
        .text_color(c.muted_fg)
        .child(h_flex().gap_1p5()
            .child(Icon::from(IconName::Layers).size_3p5().text_color(c.primary_text()))
            .child(format!("共享{host} · PID {}   ·   {count} 个会话正在生成", group.root)))
        .child(description)
}

pub(super) fn session_details(session: &Session, c: Colors) -> Div {
    let mut view = v_flex().w_full().gap_1p5();
    if let Some(data) = &session.buffers {
        let total = data.total();
        let label = format!("会话缓冲约 {}", bytes(Some(total)));
        view = view.child(h_flex().gap_2().flex_wrap().text_xs()
            .child(div().font_weight(FontWeight::MEDIUM).text_color(c.primary_text()).child(label))
            .children(context(data).map(|text| div().text_color(c.muted_fg).child(text))));
        if total != 0 {
            view = view.child(breakdown(data, c));
        }
        let counts = format!(
            "工具调用 {}   ·   排队输入 {}   ·   回放事件 {}",
            data.tool_calls, data.queued_inputs, data.replay_events,
        );
        view = view.child(div().text_xs().text_color(c.muted_fg).child(counts));
    }
    view
}

fn context(data: &SessionBuffers) -> Option<String> {
    let (used, limit) = (data.context_used?, data.context_limit?);
    if limit == 0 { return None; }
    Some(format!("上下文 {used} / {limit} tokens"))
}

fn breakdown(data: &SessionBuffers, c: Colors) -> Div {
    let metrics = [
        ("消息", data.message_bytes),
        ("工具", data.tool_bytes),
        ("输入", data.input_bytes),
        ("配置", data.config_bytes),
        ("回放", data.replay_bytes),
    ];
    let mut values = h_flex().flex_wrap().gap_x_4().gap_y_1().text_xs();
    for (title, n) in metrics {
        values = values.child(h_flex().gap_1p5()
            .child(div().text_color(c.muted_fg).child(title))
            .child(div().text_color(c.foreground).child(bytes(Some(n)))));
    }
    values
}

pub(super) fn pressure(memory: &data::Memory, c: Colors) -> Div {
    let (title, icon, color) = match memory.pressure.as_deref() {
        Some("comfortable") => ("内存充足", IconName::CircleCheck, c.primary_text()),
        Some("shrinking") => ("正在预留工具空间", IconName::Activity, c.primary_text()),
        Some("emergency") => ("系统内存紧张", IconName::TriangleAlert, c.danger()),
        _ => ("系统内存状态不可用", IconName::Info, c.muted_fg),
    };
    let available = bytes(Some(memory.available_bytes));
    let total = bytes(memory.total_bytes);
    let limits = format!(
        "收缩线 {}   ·   紧急线 {}   ·   空闲智能体预算 {}",
        bytes(memory.shrinking_reserve_bytes), bytes(memory.emergency_reserve_bytes),
        bytes(memory.idle_agent_budget_bytes),
    );
    h_flex().flex_wrap().gap_2().justify_between().text_xs().line_height(rems(1.25))
        .child(h_flex().gap_1p5().text_color(color)
            .child(Icon::from(icon).size_4())
            .child(div().font_weight(FontWeight::MEDIUM).child(title))
            .child(div().text_color(c.muted_fg).child(format!("可用 {available} / {total}"))))
        .child(div().text_color(c.muted_fg).child(limits))
}
