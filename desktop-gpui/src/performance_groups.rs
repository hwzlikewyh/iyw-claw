use super::presentation::glyph;
use super::*;
use data::{bytes, Group, Session, Stats};
use gpui_kit::base::Button as BaseButton;
impl Performance {
    pub(super) fn processes(&self, w: &mut Window, cx: &mut Context<Self>) -> Div {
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
            panel = panel.child(self.group((i, g, stats), w, cx));
        }
        panel
    }
    fn group(
        &self,
        (index, group, stats): (usize, &Group, &Stats),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        use gpui_kit::base::motion::{Easing, Presence, Transition};
        let c = Colors::get(cx);
        let open = self.expanded.contains(&group.id);
        let id = group.id.clone();
        const FOLD: Duration = Duration::from_millis(150);
        let duration = if w.is_visible() && !cx.reduce_motion() { FOLD } else { Duration::ZERO };
        let motion = Transition::new(duration).ease(|t| Easing::EaseOut.sample(t));
        let frame = Presence::new(SharedString::from(format!("process:{id}")), open)
            .transition(motion).sample(w, cx);
        let label = group_label((group, stats), frame.progress, c);
        let values = group_metrics(group);
        let button = BaseButton::new(("process-group", index))
            .accessibility_label(group.name.clone()).aria_expanded(open)
            .w_full().min_h(rems(2.625))
            .active(move |v| v.bg(c.primary.opacity(0.09)))
            .focus_visible(move |v| v.bg(c.muted).text_color(c.primary_text()))
            .child(columns(label, values).py_2p5())
            .on_click(cx.listener(move |s, _, _, cx| {
                if !s.expanded.remove(&id) { s.expanded.insert(id.clone()); }
                cx.notify();
            }));
        let rest = if open { c.panel.blend(c.primary.opacity(0.045)) } else { c.panel };
        let header = crate::control_motion::tint(button, rest, c.muted);
        let block = v_flex().border_t_1().border_color(c.border).child(header);
        if !frame.should_render() { return block; }
        let content = self.group_body(group, stats, cx).opacity(frame.progress);
        block.child(gpui_kit::base::Collapsible::new().open(open)
            .reveal(("perf-details", index), frame.progress)
            .content(content))
    }

    fn group_body(&self, group: &Group, stats: &Stats, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut body = v_flex().w_full().min_w_0();
        if group.embedded.is_some() {
            body = body.child(buffers::group_note(group, stats, c));
        }
        for i in &group.sessions {
            body = body.child(self.session(&stats.agent_sessions[*i], cx));
        }
        if group.id == "other" && group.processes.len() > 1 {
            return body.child(self.tool_processes(group, stats, cx));
        }
        for i in &group.processes {
            let p = &stats.processes[*i];
            let sub = v_flex().pl_6().gap_0p5()
                .child(div().truncate().child(text(p.display_name.clone())))
                .child(div().text_xs().text_color(c.muted_fg)
                    .child(text(format!("{} · PID {}", role(p.process_role.as_deref()), p.pid))));
            let values = [
                bytes(p.private_memory_bytes), bytes(Some(p.memory_bytes)), format!("{:.1}%", p.cpu_usage),
            ];
            body = body.child(columns(sub, values).py_2p5().hover(move |v| v.bg(c.muted.opacity(0.3))));
        }
        body
    }

    fn session(&self, s: &Session, cx: &Context<Self>) -> Div {
        let id = s.connection_id.clone();
        let busy = self.ending.contains(&id);
        let c = Colors::get(cx);
        let last = s.last_activity_at.as_deref().and_then(|time| {
            crate::relative_time::local_date_text(time, "%m-%d %H:%M")
        });
        let title = s.conversation_title.as_deref().filter(|t| !t.trim().is_empty())
            .unwrap_or("未命名对话").to_owned();
        let desc = format!("{} · {}", session_state(s), reason(s.protection_reason.as_deref()));
        let summary = v_flex().flex_1().min_w_0().gap_1()
            .child(div().truncate().font_weight(FontWeight::MEDIUM).child(title))
            .child(h_flex().flex_wrap().gap_2().text_xs().text_color(c.muted_fg)
                .child(desc).children(last.map(|date| format!("最近活动 {date}"))));
        let header = h_flex().gap_2().flex_wrap().child(summary)
            .when(matches!(s.agent_type.as_str(), "codex" | "claude_code"), |h| {
                let connection = id.clone();
                h.child(Button::new(SharedString::from(format!("session-tools-{connection}")))
                    .outline().small().h_8().rounded_full()
                    .accessibility_label("后台工具").label("后台工具")
                    .tooltip("查看此会话的长命令和后台工具")
                    .on_click(cx.listener(move |state, _, w, cx| {
                        crate::runtime_tools::open((state.api.clone(), connection.clone()), w, cx);
                    })))
            }).when(s.can_end, |h| {
            h.child(Button::new(SharedString::from(format!("end-{id}")))
                .outline().small().h_8().rounded_full().disabled(busy)
                .icon(glyph("Power", 14.))
                .label(if busy { "正在结束" } else { "结束运行会话" })
                .accessibility_label("结束运行会话")
                .on_click(cx.listener(move |s, _, _, cx| s.end_session(id.clone(), cx))))
        });
        v_flex().pl_10().pr_4().py_3().gap_2().border_t_1().border_color(c.border.opacity(0.6))
            .child(header)
            .when(s.buffers.is_some(), |v| v.child(buffers::session_details(s, c)))
    }
}

pub(super) fn fold_arrow(size: f32, progress: f32) -> gpui_kit::component::Icon {
    const QUARTER_TURN: f32 = 0.25;
    let angle = progress.clamp(0., 1.) * QUARTER_TURN;
    crate::sidebar_controls::icon(include_bytes!("../assets/dialog/ChevronRight.svg"), size)
        .flex_shrink_0()
        .transform(Transformation::rotate(percentage(angle)))
}

fn group_label((group, stats): (&Group, &Stats), progress: f32, c: Colors) -> Div {
    let count = group.embedded.map_or_else(
        || if group.processes.is_empty() {
            format!("{} 个会话", group.sessions.len())
        } else {
            format!("{} 个进程", group.processes.len())
        },
        |i| format!("{} 个会话", stats.embedded_runtimes[i].session_count),
    );
    let note = buffers::estimate(group, stats).map(|size| format!("缓冲约 {}", bytes(Some(size))));
    h_flex().gap_2().min_w_0()
        .child(fold_arrow(16., progress))
        .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(text(group.name.clone())))
        .child(div().flex_shrink_0().text_xs().text_color(c.muted_fg).child(text(count)))
        .children(note.map(|n| div().text_xs().truncate().text_color(c.primary_text()).child(n)))
}

fn group_metrics(group: &Group) -> [String; 3] {
    if group.embedded.is_some() {
        let host = if group.root == std::process::id() { "主进程内" } else { "后台共享" };
        return std::array::from_fn(|_| host.into());
    }
    if group.processes.is_empty() {
        return std::array::from_fn(|_| "—".into());
    }
    [bytes(group.private), bytes(Some(group.memory)), format!("{:.1}%", group.cpu)]
}

pub(super) fn columns(label: Div, values: [String; 3]) -> Div {
    let mut row = h_flex()
        .w_full()
        .px_4()
        .gap_2()
        .child(div().flex_1().min_w_0().child(label));
    for (value, w) in values.into_iter().zip([96., 96., 64.]) {
        row = row.child(div().w(rems(w / 16.)).flex_shrink_0().text_right().child(text(value)));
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
        Some("desktop") => "桌面进程",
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
        "error" => "连接异常",
        "disconnected" => "已断开",
        _ if !s.recoverable => "已连接",
        _ if s.protection_reason.is_some() => "受保护",
        _ => "空闲",
    }
}
fn reason(r: Option<&str>) -> &str {
    match r {
        None => "可安全结束",
        Some("connection_not_idle") => "连接未空闲",
        Some("session_not_linked") => "会话尚未绑定",
        Some("session_not_recoverable") => "暂不支持可靠恢复",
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
