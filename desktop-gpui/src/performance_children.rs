use super::{
    data::{bytes, Group, Process, Stats},
    presentation::glyph,
    process_groups::columns,
    *,
};
use std::collections::HashMap;

struct Branch<'a> {
    head: &'a Process,
    members: Vec<&'a Process>,
    private: Option<u64>,
    working: u64,
    cpu: f64,
}

// 只汇总后台已确认的附属进程。PID 仅用于展示，不能当作星河的终端编号。
fn branches<'a>(group: &Group, stats: &'a Stats) -> Vec<Branch<'a>> {
    let members: HashMap<_, _> = group
        .processes
        .iter()
        .map(|i| &stats.processes[*i])
        .map(|p| (p.pid, p))
        .collect();
    let mut groups = HashMap::new();
    for &p in members.values() {
        let mut head = p;
        for _ in 0..members.len() {
            let Some(parent) = head.parent_pid.and_then(|id| members.get(&id)) else {
                break;
            };
            if parent.pid == head.pid {
                break;
            }
            head = parent;
        }
        let row = groups.entry(head.pid).or_insert_with(|| Branch {
            head,
            members: vec![],
            private: Some(0),
            working: 0,
            cpu: 0.,
        });
        row.members.push(p);
        row.private = row.private.zip(p.private_memory_bytes).map(|(a, b)| a + b);
        row.working += p.memory_bytes;
        row.cpu += p.cpu_usage;
    }
    let mut rows: Vec<_> = groups.into_values().collect();
    rows.sort_by_key(|row| {
        (
            std::cmp::Reverse(row.private.unwrap_or(row.working)),
            row.head.pid,
        )
    });
    rows
}

impl Performance {
    pub(super) fn tool_processes(&self, group: &Group, stats: &Stats, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut view = v_flex().w_full().min_w_0().child(
            div()
                .px_4()
                .py_2()
                .text_xs()
                .text_color(c.muted_fg)
                .child("按父进程汇总。要停止工具，请在对应会话中打开“后台工具”。"),
        );
        for b in branches(group, stats) {
            let id = format!("child-{}", b.head.pid);
            let open = self.expanded.contains(&id);
            let name = format!("{} · PID {}", b.head.display_name, b.head.pid);
            let label = h_flex()
                .pl_4()
                .gap_1p5()
                .min_w_0()
                .child(
                    glyph("ChevronDown", 14.).transform(Transformation::rotate(percentage(
                        if open { 0. } else { -0.25 },
                    ))),
                )
                .child(div().min_w_0().truncate().child(name.clone()))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(c.muted_fg)
                        .child(format!("{} 个进程", b.members.len())),
                );
            let values = [
                bytes(b.private),
                bytes(Some(b.working)),
                format!("{:.1}%", b.cpu),
            ];
            let header = gpui_kit::base::Button::new(("tool-branch", b.head.pid as usize))
                .w_full()
                .aria_expanded(open)
                .accessibility_label(name)
                .hover(move |v| v.bg(c.muted))
                .focus_visible(move |v| v.bg(c.muted))
                .child(columns(label, values).py_2())
                .on_click(cx.listener(move |s, _, _, cx| {
                    if !s.expanded.remove(&id) {
                        s.expanded.insert(id.clone());
                    }
                    cx.notify();
                }));
            view = view.child(header);
            if open {
                view = view.children(process_rows(b, c));
            }
        }
        view
    }
}

fn process_rows(mut b: Branch<'_>, c: Colors) -> Vec<Div> {
    b.members.sort_by_key(|p| {
        (
            p.pid != b.head.pid,
            std::cmp::Reverse(p.memory_bytes),
            p.pid,
        )
    });
    b.members
        .into_iter()
        .map(|p| {
            let sub = div()
                .pl_10()
                .text_xs()
                .min_w_0()
                .truncate()
                .child(format!("{} · PID {}", p.display_name, p.pid));
            columns(
                sub,
                [
                    bytes(p.private_memory_bytes),
                    bytes(Some(p.memory_bytes)),
                    format!("{:.1}%", p.cpu_usage),
                ],
            )
            .text_xs()
            .text_color(c.muted_fg)
            .py_1p5()
        })
        .collect()
}
