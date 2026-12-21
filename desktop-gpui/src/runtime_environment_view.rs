use super::*;
use crate::workspace_settings::navigation::glyph;
const PAGE_DESCRIPTION: &str = "检测并修复当前连接宿主所需的运行组件。";
const REPAIR_DESCRIPTION: &str =
    "仅修复异常的基础工具，保留工作区、设置、对话及桌面共享授权。智能体请在「设置 → 智能体」中检测和修复。";

fn section(title: &'static str, description: Option<&'static str>, body: Div, c: Colors) -> Div {
    let heading = v_flex()
        .px_4()
        .py_3()
        .border_b_1()
        .border_color(c.border)
        .child(
            div()
                .text_sm()
                .line_height(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(text(title)),
        )
        .when_some(description, |v, d| {
            v.child(
                div()
                    .mt_1()
                    .text_xs()
                    .line_height(px(20.))
                    .text_color(c.muted_fg)
                    .child(text(d)),
            )
        });
    v_flex()
        .w_full()
        .border_1()
        .border_color(c.border)
        .rounded(px(14.))
        .overflow_hidden()
        .bg(c.panel)
        .child(heading)
        .child(body)
}
impl RuntimeEnvironment {
    fn header(&self, c: Colors, cx: &Context<Self>) -> Div {
        let title = h_flex()
            .gap(px(10.))
            .child(
                h_flex()
                    .size(px(28.))
                    .rounded(px(8.))
                    .bg(c.muted)
                    .justify_center()
                    .child(glyph("Wrench", 16.).text_color(c.muted_fg)),
            )
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text("运行环境")),
            );
        let refresh = Button::new("runtime-check")
            .outline()
            .small()
            .h(px(32.))
            .rounded_full()
            .bg(c.field())
            .icon(glyph("RefreshCw", 16.))
            .disabled(self.busy.is_some())
            .label("重新检测")
            .accessibility_label("重新检测")
            .on_click(cx.listener(|s, _, _, cx| s.check(cx)));
        h_flex()
            .items_start()
            .justify_between()
            .gap_3()
            .pb_1()
            .child(
                v_flex().gap(px(6.)).flex_1().child(title).child(
                    div()
                        .text_sm()
                        .text_color(c.muted_fg)
                        .line_height(relative(1.625))
                        .child(text(PAGE_DESCRIPTION)),
                ),
            )
            .child(refresh)
    }
    fn repair_panel(&self, c: Colors, w: &Window, cx: &Context<Self>) -> Div {
        let writer = self.report.as_ref().is_some_and(|r| r.writer_busy);
        let offline = self.report.as_ref().is_some_and(|r| r.offline);
        let working = self.busy == Some(Busy::Repair);
        let label = if working {
            "正在修复运行环境…"
        } else {
            "修复运行环境"
        };
        let button = gpui_kit::base::Button::new("runtime-repair")
            .accessibility_label(label)
            .disabled(self.busy.is_some() || writer)
            .h(px(36.))
            .px_3()
            .flex()
            .gap(px(6.))
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(c.primary)
            .text_color(white())
            .font_weight(FontWeight::MEDIUM)
            .when(working && w.is_visible() && !cx.reduce_motion(), |b| {
                b.child(Spinner::new())
            })
            .when(!working, |b| b.child(glyph("Wrench", 16.)))
            .child(text(label))
            .on_click(cx.listener(|s, _, _, cx| s.request(Busy::Repair, cx)));
        let note = |s: &'static str| {
            div()
                .text_xs()
                .line_height(px(16.))
                .text_color(c.muted_fg)
                .child(text(s))
        };
        let body = v_flex()
            .p_4()
            .gap_3()
            .when(
                self.report.is_some() || self.busy.is_some() || self.error.is_some(),
                |v| v.child(div().line_height(px(20.)).child(text(self.summary()))),
            )
            .when(writer, |v| {
                v.child(note("另一个窗口正在准备运行环境，完成后可重新检测。"))
            })
            .when(offline, |v| {
                v.child(note("当前离线，正在使用最近可用的环境。"))
            })
            .child(h_flex().child(button))
            .when(working, |v| v.child(note("正在修复运行环境…")))
            .when_some(self.error.clone(), |v, e| {
                v.child(div().text_sm().text_color(c.danger()).child(text(e)))
            })
            .when(self.repaired, |v| {
                v.child(
                    div()
                        .text_sm()
                        .text_color(rgb(0x16a34a))
                        .child(text("基础工具已修复并通过检测。")),
                )
            });
        section("修复运行环境", Some(REPAIR_DESCRIPTION), body, c)
    }
    fn components(&self, r: &Report, c: Colors) -> Div {
        let mut list = v_flex();
        let known = [("node", "Node.js"), ("git", "Git"), ("uv", "uv")];
        let mut first = true;
        for (key, label) in known {
            if let Some(item) = r.components.iter().find(|v| v.component_id == key) {
                let desc = [Some(item.version.as_str()), item.last_error.as_deref()]
                    .into_iter()
                    .flatten()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                list = list.child(component_row((label, desc, item.ready()), first, c));
                first = false;
            }
        }
        let others: Vec<_> = r
            .components
            .iter()
            .filter(|v| !known.iter().any(|(k, _)| *k == v.component_id))
            .collect();
        if !others.is_empty() {
            let desc = others
                .iter()
                .filter(|v| !v.ready())
                .filter_map(|v| v.last_error.as_deref())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            list = list.child(component_row(
                ("基础组件", desc, others.iter().all(|v| v.ready())),
                first,
                c,
            ));
        }
        if r.components.is_empty() {
            list = list.child(
                div()
                    .px_4()
                    .py_3()
                    .text_color(c.muted_fg)
                    .child(text("未检测到已安装的组件，可修复环境以准备运行组件。")),
            );
        }
        section("环境组件", None, list, c)
    }
}
fn component_row(item: (&'static str, String, bool), first: bool, c: Colors) -> Div {
    let (name, desc, ready) = item;
    let color = if ready { 0x16a34a } else { 0xd97706 };
    let info = v_flex()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .text_sm()
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .child(text(name)),
        )
        .when(!desc.is_empty(), |v| {
            v.child(
                div()
                    .mt(px(2.))
                    .text_xs()
                    .line_height(px(20.))
                    .text_color(c.muted_fg)
                    .child(text(desc)),
            )
        });
    let icon = if ready {
        include_bytes!("../assets/settings/CircleCheck.svg").as_slice()
    } else {
        include_bytes!("../assets/account/AlertCircle.svg").as_slice()
    };
    h_flex()
        .w_full()
        .px_4()
        .py_3()
        .gap_4()
        .when(!first, |v| {
            v.border_t_1().border_color(c.border.opacity(0.6))
        })
        .child(info)
        .child(
            h_flex()
                .gap(px(6.))
                .text_xs()
                .text_color(rgb(color))
                .child(crate::sidebar_controls::icon(icon, 16.))
                .child(text(if ready { "已就绪" } else { "需要处理" })),
        )
}
impl Render for RuntimeEnvironment {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let page = v_flex()
            .w_full()
            .px(px(if f32::from(w.viewport_size().width) >= 640. {
                20.
            } else {
                16.
            }))
            .py_5()
            .gap_5()
            .text_sm()
            .child(self.header(c, cx))
            .child(self.repair_panel(c, w, cx))
            .when_some(self.report.as_ref(), |v, r| v.child(self.components(r, c)));
        div()
            .id("runtime-settings-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(page)
    }
}
