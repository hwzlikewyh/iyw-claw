use super::presentation::glyph;
use super::*;
use data::{bytes, Group, Session, Stats};
use gpui_kit::base::Button as BaseButton;
impl Performance {
    pub(super) fn processes(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let head = h_flex()
            .justify_between()
            .px_4()
            .py_3()
            .bg(c.muted.opacity(0.3))
            .border_b_1()
            .border_color(c.border)
            .child(text("进程占用"))
            .when(!self.updated.is_empty(), |h| {
                h.child(
                    div()
                        .text_xs()
                        .text_color(c.muted_fg)
                        .child(text(format!("更新于 {}", self.updated))),
                )
            });
        let mut panel = v_flex()
            .rounded(px(10.))
            .overflow_hidden()
            .border_1()
            .border_color(c.border)
            .child(head);
        let Some(stats) = &self.stats else {
            return panel.child(empty(self.loading, c));
        };
        if self.groups.is_empty() {
            return panel.child(empty(self.loading, c));
        }
        panel = panel.child(
            columns(
                title("进程组"),
                ["私有内存".into(), "工作集".into(), "CPU".into()],
            )
            .text_xs()
            .py_2()
            .text_color(c.muted_fg),
        );
        for (i, g) in self.groups.iter().enumerate() {
            panel = panel.child(self.group(i, g, stats, cx));
        }
        panel
    }
    fn group(&self, index: usize, g: &Group, stats: &Stats, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let open = self.expanded.contains(&g.id);
        let id = g.id.clone();
        let count = g.embedded.map_or_else(
            || if g.processes.is_empty() {
                format!("{} 个会话 · 暂无进程采样", g.sessions.len())
            } else {
                format!("{} 个进程", g.processes.len())
            },
            |i| format!("{} 个会话", stats.embedded_runtimes[i].session_count),
        );
        let label =
            h_flex()
                .gap_2()
                .min_w_0()
                .child(
                    glyph("ChevronDown", 16.).transform(Transformation::rotate(percentage(
                        if open { 0. } else { -0.25 },
                    ))),
                )
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(text(g.name.clone())),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(c.muted_fg)
                        .child(text(count)),
                );
        let values = if g.embedded.is_some() {
            std::array::from_fn(|_| "主进程内".into())
        } else if g.processes.is_empty() {
            std::array::from_fn(|_| "—".into())
        } else {
            [
                bytes(g.private),
                bytes(Some(g.memory)),
                format!("{:.1}%", g.cpu),
            ]
        };
        let button = BaseButton::new(("process-group", index))
            .accessibility_label(g.name.clone())
            .w_full()
            .bg(c.muted.opacity(0.2))
            .hover(move |b| b.bg(c.muted.opacity(0.35)))
            .child(columns(label, values).py_3())
            .on_click(cx.listener(move |s, _, _, cx| {
                if !s.expanded.remove(&id) {
                    s.expanded.insert(id.clone());
                }
                cx.notify();
            }));
        let mut block = v_flex().border_t_1().border_color(c.border).child(button);
        if open {
            if g.processes.is_empty() {
                if let Some(host) = stats.processes.iter().find(|p| {
                    if g.embedded.is_some() { p.pid == g.root } else { p.is_main_process }
                }) {
                    let label = if g.embedded.is_some() { "共享宿主总量" } else { "后端进程总量（参考）" };
                    block = block.child(columns(
                        div().text_xs().child(text(format!("{label} · PID {}", host.pid))),
                        [bytes(host.private_memory_bytes), bytes(Some(host.memory_bytes)), format!("{:.1}%", host.cpu_usage)],
                    ).py_2());
                }
            }
            for i in &g.sessions {
                block = block.child(self.session(&stats.agent_sessions[*i], cx));
            }
            for i in &g.processes {
                let p = &stats.processes[*i];
                let sub = v_flex()
                    .pl_6()
                    .child(div().truncate().child(text(p.display_name.clone())))
                    .child(div().text_xs().text_color(c.muted_fg).child(text(format!(
                        "{} · PID {}",
                        role(p.process_role.as_deref()),
                        p.pid
                    ))));
                block = block.child(
                    columns(
                        sub,
                        [
                            bytes(p.private_memory_bytes),
                            bytes(Some(p.memory_bytes)),
                            format!("{:.1}%", p.cpu_usage),
                        ],
                    )
                    .py(px(10.)),
                );
            }
        }
        block
    }
    fn session(&self, s: &Session, cx: &Context<Self>) -> Div {
        let id = s.connection_id.clone();
        let busy = self.ending.contains(&id);
        let desc = format!(
            "{} · {}",
            session_state(s),
            reason(s.protection_reason.as_deref())
        );
        h_flex()
            .px_4()
            .py_3()
            .justify_between()
            .gap_3()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div().truncate().child(text(
                            s.conversation_title
                                .clone()
                                .unwrap_or_else(|| "未命名对话".into()),
                        )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(Colors::get(cx).muted_fg)
                            .child(text(desc)),
                    ),
            )
            .when(s.can_end, |h| {
                h.child(
                    Button::new(SharedString::from(format!("end-{id}")))
                        .outline()
                        .small()
                        .disabled(busy)
                        .icon(glyph("Power", 14.))
                        .label(if busy {
                            "正在结束"
                        } else {
                            "结束运行会话"
                        })
                        .accessibility_label("结束运行会话")
                        .on_click(cx.listener(move |s, _, _, cx| s.end_session(id.clone(), cx))),
                )
            })
    }
}
fn columns(label: Div, values: [String; 3]) -> Div {
    let mut row = h_flex()
        .w_full()
        .px_4()
        .gap_2()
        .child(div().flex_1().min_w_0().child(label));
    for (value, w) in values.into_iter().zip([96., 96., 64.]) {
        row = row.child(div().w(px(w)).text_right().child(text(value)));
    }
    row
}
fn title(s: &'static str) -> Div {
    div().child(text(s))
}
fn empty(loading: bool, c: Colors) -> Div {
    div()
        .p_8()
        .text_center()
        .text_sm()
        .text_color(c.muted_fg)
        .child(text(if loading {
            "加载中..."
        } else {
            "暂无进程数据"
        }))
}
fn role(name: Option<&str>) -> &str {
    match name {
        Some("main") => "主进程",
        Some("controller") => "控制器",
        Some("browser") => "浏览器",
        Some("renderer") => "渲染器",
        Some("gpu-process") => "GPU",
        Some("utility") => "工具进程",
        Some("crashpad-handler") => "崩溃处理",
        Some("launcher") => "启动器",
        _ => "子进程",
    }
}
fn session_state(s: &Session) -> &str {
    match s.status.as_str() {
        "connecting" => "正在恢复",
        "prompting" => "运行中",
        _ if !s.recoverable => "不支持恢复",
        _ if s.protection_reason.is_some() => "受保护",
        _ => "可自动恢复",
    }
}
fn reason(r: Option<&str>) -> &str {
    match r {
        None => "可安全结束",
        Some("connection_not_idle") => "连接未空闲",
        Some("session_not_linked") => "会话尚未绑定",
        Some("session_not_recoverable") => "Agent 不支持可靠恢复",
        Some("session_recovery_failed") => "最近恢复失败",
        Some("turn_in_progress") => "正在生成或结算",
        Some("permission_pending") => "等待权限确认",
        Some("question_pending") => "等待用户回答",
        Some("confirmation_pending") => "等待渠道确认",
        Some("background_turn_active") => "后台回合运行中",
        Some("tool_call_active") => "工具调用运行中",
        Some("delegation_active") => "子 Agent 运行中",
        Some("background_task_active") => "后台任务运行中",
        Some("terminal_active") => "终端任务运行中",
        Some("agent_input_pending") => "消息队列待处理",
        Some("client_input_pending") => "存在未发送内容",
        Some("conversation_visible") => "对话当前可见",
        Some("recently_active") => "最近使用保护期",
        Some(v) => v,
    }
}
