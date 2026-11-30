use crate::{appearance::Colors, session_usage::number, workspace::Workspace};
use gpui_kit::{
    assets::IconName,
    base::{Button, Popover},
    component::{h_flex, v_flex, Icon},
    prelude::FluentBuilder,
    *,
};

impl Workspace {
    pub(crate) fn session_usage_ring(&self, cx: &Context<Self>) -> impl IntoElement {
        let percent = self.session_usage.percent(self.usage_agent());
        let c = Colors::get(cx);
        let (owner, reload) = (cx.weak_entity(), cx.weak_entity());
        Popover::new("session-context-usage")
            .anchor(Anchor::BottomRight)
            .offset(px(8.))
            .trigger(usage_trigger(percent, c))
            .on_open_change(move |open, _, cx| {
                if *open {
                    let _ = reload.update(cx, |s, cx| s.refresh_session_usage(cx));
                }
            })
            .content(move |_, w, cx| {
                let Some(owner) = owner.upgrade() else {
                    return div();
                };
                let detail = w.use_keyed_state("session-usage-details", cx, |_, _| false);
                let expanded = *detail.read(cx);
                let workspace = owner.read(cx);
                let max_width = (w.viewport_size().width - px(32.)).max(px(0.));
                let max_height = (w.viewport_size().height - px(32.)).max(px(0.));
                let content = workspace
                    .usage_panel(cx)
                    .child(disclosure(detail, expanded, c))
                    .when(expanded, |panel| {
                        panel.child(workspace.usage_details(workspace.usage_agent(), cx))
                    });
                div()
                    .relative()
                    .w(rems(18.5))
                    .max_w(max_width)
                    .rounded(rems(1.125))
                    .border_1()
                    .border_color(c.border)
                    .bg(c.panel)
                    .shadow_lg()
                    .child(
                        content
                            .id("session-usage-scroll")
                            .max_h(max_height)
                            .overflow_y_scroll(),
                    )
                    .child(close_button(cx.weak_entity()))
            })
    }

    fn usage_agent(&self) -> &str {
        self.selected
            .as_ref()
            .map_or(self.agent.as_str(), |s| &s.agent_type)
    }

    fn usage_panel(&self, cx: &App) -> Div {
        let c = Colors::get(cx);
        let agent = self.usage_agent();
        let usage = &self.session_usage;
        let points = usage.usage(agent);
        let mut panel = v_flex()
            .w_full()
            .p_4()
            .gap_3()
            .text_xs()
            .child(
                div()
                    .pr_6()
                    .font_weight(FontWeight::MEDIUM)
                    .child("上下文用量"),
            )
            .child(context_summary(usage, agent, c))
            .child(row(
                "会话点数",
                points
                    .as_ref()
                    .and_then(|p| p.points())
                    .map_or("未上报".into(), |v| format!("{v} 点")),
                c,
            ));
        if let Some(error) = &usage.error {
            panel = panel.child(div().text_color(c.danger()).child(error.clone()));
        }
        if usage.loading {
            panel = panel.child(div().text_color(c.muted_fg).child("正在刷新…"));
        }
        if let Some(points) = &points {
            for (label, amount) in points.breakdown() {
                panel = panel.child(row(&label, format!("{amount} 点"), c));
            }
        }
        panel
    }
}

fn row(label: &str, value: String, c: Colors) -> Div {
    h_flex()
        .w_full()
        .justify_between()
        .items_start()
        .gap_4()
        .py(rems(0.125))
        .child(div().text_color(c.muted_fg).child(label.to_owned()))
        .child(div().text_right().min_w_0().child(value))
}

fn ring(percent: Option<f32>, c: Colors) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            const STEPS: usize = 96;
            let radius = bounds.size.width * 0.4;
            for i in 0..STEPS {
                let active =
                    percent.is_some_and(|p| (i as f32 / STEPS as f32) < p.clamp(0., 100.) / 100.);
                if percent.is_none() && (i / 4) % 2 == 1 {
                    continue;
                }
                let at = |n: usize| {
                    let angle = n as f32 / STEPS as f32 * std::f32::consts::TAU
                        - std::f32::consts::FRAC_PI_2;
                    bounds.center() + point(radius * angle.cos(), radius * angle.sin())
                };
                let mut path = PathBuilder::stroke(bounds.size.width * 0.125);
                path.move_to(at(i));
                path.line_to(at(i + 1));
                if let Ok(path) = path.build() {
                    let color = if percent.is_some_and(|p| p >= 90.) {
                        rgb(0xf59e0b)
                    } else {
                        rgb(if c.dark { 0x60a5fa } else { 0x3b82f6 })
                    };
                    w.paint_path(
                        path,
                        if active {
                            color.into()
                        } else {
                            c.muted_fg.opacity(0.25)
                        },
                    );
                }
            }
        },
    )
    .size(rems(1.25))
}

#[path = "session_usage_details.rs"]
mod details;

fn usage_trigger(percent: Option<f32>, c: Colors) -> Button {
    let label = percent.map_or("未上报".into(), |p| format!("{p:.1}%"));
    Button::new("session-usage-ring")
        .size(rems(1.75))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .accessibility_label(format!("上下文用量详情：{label}"))
        .hover(move |b| b.bg(c.muted))
        .child(ring(percent, c))
}

fn disclosure(detail: Entity<bool>, expanded: bool, c: Colors) -> Button {
    Button::new("expand-session-usage")
        .text_size(rems(0.6875))
        .text_color(c.muted_fg)
        .flex()
        .gap_1()
        .items_center()
        .justify_start()
        .accessibility_label("用量明细")
        .child(
            Icon::from(if expanded {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .size(px(12.)),
        )
        .child("用量明细")
        .on_click(move |_, w, cx| {
            detail.update(cx, |s, _| *s = !*s);
            w.refresh();
        })
}

fn close_button(close: WeakEntity<gpui_kit::base::PopoverState>) -> Button {
    Button::new("close-context-usage")
        .absolute()
        .right_3()
        .top_3()
        .size(px(24.))
        .accessibility_label("关闭用量详情")
        .child(Icon::from(IconName::X).size(px(14.)))
        .on_click(move |_, w, cx| {
            let _ = close.update(cx, |s, cx| s.dismiss(w, cx));
        })
}

fn context_summary(usage: &crate::session_usage::SessionUsage, agent: &str, c: Colors) -> Div {
    let (used, maximum) = usage.context(agent);
    let percent = usage.percent(agent);
    v_flex()
        .gap(rems(0.625))
        .child(
            h_flex()
                .items_baseline()
                .gap_2()
                .child(
                    div()
                        .text_size(rems(1.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(percent.map_or("—".into(), |p| format!("{p:.1}%"))),
                )
                .child(
                    div()
                        .text_size(rems(0.6875))
                        .text_color(c.muted_fg)
                        .child(format!("已用 {} / {}", number(used), number(maximum))),
                ),
        )
        .child(
            div()
                .w_full()
                .h(rems(0.375))
                .rounded_full()
                .bg(c.muted)
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(percent.unwrap_or(0.).clamp(0., 100.) / 100.))
                        .bg(if percent.is_some_and(|p| p >= 90.) {
                            rgb(0xf59e0b)
                        } else {
                            rgb(0x3b82f6)
                        }),
                ),
        )
        .when(percent.is_none(), |p| {
            p.child(
                div()
                    .text_color(c.muted_fg)
                    .child("当前会话尚未上报上下文用量"),
            )
        })
}
