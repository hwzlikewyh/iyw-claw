use super::*;
use crate::{turn_usage::Usage, workspace::Workspace};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button as Trigger, ButtonVariants},
        h_flex,
        popover::Popover,
        tooltip::Tooltip,
    },
};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Stats {
    models: Vec<String>,
    usage: Option<Usage>,
    elapsed: String,
    rate: Option<String>,
    completed: String,
    has_text: bool,
}

impl Stats {
    pub fn read(records: &[Rc<Record>], duration: Option<u64>) -> Self {
        if records[0].role != "assistant" {
            return Self::default();
        }
        let assistants = records.iter().filter(|r| r.role == "assistant");
        let mut models = Vec::new();
        for name in assistants.clone().filter_map(|r| r.model.as_ref()) {
            if !models.contains(name) {
                models.push(name.clone());
            }
        }
        let usage = Usage::merged(assistants.clone().filter_map(|r| r.usage.as_ref()));
        let rate = usage
            .as_ref()
            .and_then(|u| {
                duration
                    .filter(|d| *d > 0 && u.output_tokens > 0)
                    .map(|ms| format!("{:.1}", 1000. * u.output_tokens as f64 / ms as f64))
            })
            .filter(|r| r != "0.0");
        let completed = assistants
            .last()
            .and_then(|r| crate::relative_time::MessageTime::parse(&r.completed_at, true))
            .map(|t| t.local_clock)
            .unwrap_or_default();
        let elapsed = duration
            .map(|_| {
                crate::process_surface::completion_label(duration)
                    .trim_start_matches("已完成 ")
                    .to_owned()
            })
            .unwrap_or_else(|| "未记录".into());
        Self {
            models,
            usage,
            elapsed,
            rate,
            completed,
            has_text: records.iter().any(|r| {
                r.blocks
                    .iter()
                    .any(|b| matches!(b, super::super::source::Block::Text(_)))
            }),
        }
    }
}

impl Turn {
    pub(crate) fn copied_text(&self) -> String {
        self.records
            .iter()
            .flat_map(|r| r.blocks.iter())
            .filter_map(|b| match b {
                super::super::source::Block::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub(crate) fn footer(
        &self,
        workspace: &Workspace,
        target: (WeakEntity<Workspace>, usize),
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let (owner, index) = target;
        let theme = Colors::get(cx);
        let mut row = h_flex()
            .flex_wrap()
            .min_w_0()
            .gap(px(2.))
            .text_xs()
            .text_color(theme.muted_fg);
        if self.stats.has_text {
            row = row.child(self.copy_action(owner.clone(), window, cx));
        }
        if let Some(target)=self.records.iter().rev().find_map(|r|r.fork_target.clone())
            .filter(|_|workspace.selected.as_ref().is_some_and(|c|matches!(c.agent_type.as_str(),"codex"|"claude_code"|"open_code"))) {
            row=row.child(action("分叉会话",IconName::GitFork,theme)
                .disabled(!workspace.can_fork()).on_click(move|_,_,cx|{
                    let _=owner.update(cx,|s,cx|s.fork_at(target.clone(),cx));
                }));
        }
        let last_model=workspace.selected.as_ref().filter(|s|s.agent_type=="claude_code")
            .filter(|_|(0..workspace.history.len()).rev().find(|i|workspace.history.row(*i).1.role()=="assistant")==Some(index))
            .and(workspace.session_usage.last_model.as_deref());
        for model in &self.stats.models {
            row = row.child(model_label(
                (model, last_model, self.stats.usage.as_ref()),
                workspace,
                cx,
            ));
        }
        row = row.child(div().px_2().child(format!("用时：{}", self.stats.elapsed)));
        if let Some(jump) = self.jump_action(workspace, index, theme) {
            row = row.child(jump);
        }
        if !self.stats.completed.is_empty() {
            row = row.child(div().px_2().child(self.stats.completed.clone()));
        }
        let metrics = self.output_metrics(theme);
        let footer = footer_layout(self.body_id.clone(), (row, metrics), (window, cx));
        self.timeline.animate_footer(footer, window, cx)
    }
    fn jump_action(&self, workspace: &Workspace, index: usize, theme: Colors) -> Option<Button> {
        let previous = workspace.history.preceding_user(index)?;
        let scroll = workspace.history.layout.clone();
        Some(
            action("跳转到上一条用户消息", IconName::ArrowUpToLine, theme).on_click(
                move |_, w, _| {
                    scroll.scroll_to(ListOffset {
                        item_ix: previous + 1,
                        offset_in_item: px(0.),
                    });
                    w.refresh();
                },
            ),
        )
    }
    fn output_metrics(&self, theme: Colors) -> Div {
        let mut metrics = h_flex()
            .flex_wrap()
            .gap_3()
            .text_size(px(11.))
            .text_color(theme.muted_fg);
        if let Some(rate) = &self.stats.rate {
            metrics = metrics.child(
                div()
                    .id("output-rate")
                    .role(Role::Label)
                    .aria_label(format!("{rate} tok/s"))
                    .whitespace_nowrap()
                    .child(format!("{rate} tok/s")),
            );
        }
        if let Some(ms)=self.first_response_ms {
            metrics=metrics.child(div().text_size(px(11.)).child(format!("首字响应 {:.2} s",ms as f64/1000.)));
        }
        if let Some((usage, points)) = self
            .stats
            .usage
            .as_ref()
            .and_then(|u| Some((u, u.points()?)))
        {
            metrics = metrics.child(usage_button(usage.clone(), points, theme));
        }
        metrics
    }
    fn copy_action(
        &self,
        owner: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut App,
    ) -> Button {
        let theme = Colors::get(cx);
        let key = self.records[0].key.clone();
        let feedback = window.use_keyed_state(
            SharedString::from(format!("copied:{}", self.body_id)),
            cx,
            |_, _| false,
        );
        let copied = *feedback.read(cx);
        let weak = owner;
        let name = if copied { "已复制" } else { "复制" };
        action(
            name,
            if copied {
                IconName::Check
            } else {
                IconName::Copy
            },
            theme,
        )
        .on_click(move |_, w, cx| {
            if *feedback.read(cx) {
                return;
            }
            let Some(work) = weak.upgrade() else { return };
            let Some(turn) = work.read(cx).history.find_row(&key) else {
                return;
            };
            cx.write_to_clipboard(ClipboardItem::new_string(turn.copied_text()));
            feedback.update(cx, |s, _| *s = true);
            w.refresh();
            let state = feedback.downgrade();
            w.spawn(cx, async move |cx| {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let _ = cx.update(|w, cx| {
                    let _ = state.update(cx, |s, _| *s = false);
                    w.refresh();
                });
            })
            .detach();
        })
    }
}

fn footer_layout(
    key: SharedString,
    (row, metrics): (Div, Div),
    (w, cx): (&mut Window, &mut App),
) -> Div {
    let state = w.use_keyed_state(
        SharedString::from(format!("footer-width:{key}")),
        cx,
        |_, _| false,
    );
    let narrow = *state.read(cx);
    let weak = state.downgrade();
    let footer = h_flex()
        .w_full()
        .min_w_0()
        .pt_2()
        .gap_x_4()
        .gap_y_1()
        .flex_wrap()
        .child(row)
        .child(metrics.when(narrow, |m| m.w_full()));
    div()
        .w_full()
        .min_w_0()
        .on_children_prepainted(move |children, w, cx| {
            let Some(bounds) = children.first() else {
                return;
            };
            let next = bounds.size.width <= px(620.);
            if next != narrow {
                let weak = weak.clone();
                w.defer(cx, move |w, cx| {
                    let _ = weak.update(cx, |value, _| *value = next);
                    w.refresh();
                });
            }
        })
        .child(footer)
}

fn action(name: &'static str, icon: IconName, c: Colors) -> Button {
    Button::new(name)
        .accessibility_label(name)
        .size(px(32.))
        .flex()
        .justify_center()
        .items_center()
        .rounded(px(8.))
        .text_color(c.muted_fg)
        .hover(move |s| s.bg(c.muted).text_color(c.foreground))
        .focus_visible(move |s| s.bg(c.muted))
        .child(Icon::from(icon).size(px(16.)))
        .tooltip(move |w, cx| Tooltip::new(name).build(w, cx))
}

#[path = "turn_usage_panel.rs"]
mod usage_panel;
use usage_panel::usage_button;
#[path = "turn_model_label.rs"]
mod model;
use model::model_label;
