use super::*;
use gpui_kit::component::{ActiveTheme, Icon};

#[derive(Clone)]
struct DragAgent {
    id: String,
    title: String,
}
impl Render for DragAgent {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        h_flex()
            .p_3()
            .gap_2()
            .rounded(rems(0.625))
            .bg(c.panel)
            .border_1()
            .border_color(c.primary)
            .child(Icon::from(IconName::GripVertical).size_4())
            .child(self.title.clone())
    }
}
impl Agents {
    pub(super) fn agent_list(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let cards = self
            .agents
            .iter()
            .filter(|a| key(a) != "codex")
            .enumerate()
            .map(|(i, a)| self.agent_card((i, a), cx));
        v_flex()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .rounded(rems(0.625))
            .border_1()
            .border_color(c.border)
            .bg(c.panel)
            .child(
                div()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(c.border)
                    .text_xs()
                    .line_height(rems(1.))
                    .text_color(c.muted_fg)
                    .child(label(&["agentList"])),
            )
            .child(
                v_flex()
                    .id("agent-card-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_2()
                    .gap_2()
                    .children(cards),
            )
    }
    fn agent_card(&self, (index, agent): (usize, &Value), cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let id = key(agent).to_owned();
        let target = id.clone();
        let selected = self.selected == id;
        let enabled = agent["enabled"] == true
            && agent["installed_version"]
                .as_str()
                .is_some_and(|v| !v.is_empty());
        let title = name(agent);
        let drag = DragAgent {
            id: id.clone(),
            title: title.clone(),
        };
        let grip = div()
            .id(("agent-drag-handle", index))
            .role(Role::Button)
            .aria_label(format!("拖拽排序 {title}"))
            .size_6().flex_shrink_0().flex().items_center().justify_center()
            .rounded(px(6.))
            .tooltip(|w, cx| gpui_kit::component::tooltip::Tooltip::new("拖拽排序").build(w, cx))
            .hover(move |v| v.bg(c.muted).text_color(c.foreground))
            .on_click(|_, _, cx| cx.stop_propagation())
            .cursor_grab()
            .text_color(c.muted_fg)
            .child(Icon::from(IconName::GripVertical).size(px(14.)))
            .when(!self.busy, |v| {
                v.on_drag(drag, |v, _, _, cx| cx.new(|_| v.clone()))
            });
        let identity = h_flex()
            .gap_2p5()
            .min_w_0()
            .child(grip)
            .child(agent_icon(&id, 20., 32., cx))
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_sm()
                                    .line_height(rems(1.25))
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(title.clone()),
                            )
                            .child(div().size_2().rounded_full().bg(if enabled {
                                rgb(0x10b981).into()
                            } else {
                                c.muted_fg.opacity(0.35)
                            })),
                    )
                    .child(
                        form::status(self.install_label(agent, enabled), false, cx)
                            .text_size(rems(0.6875))
                            .line_height(rems(1.5)),
                    ),
            );
        let refresh_id = id.clone();
        let refresh = Button::new(("agent-card-check", index))
            .ghost()
            .size_6()
            .rounded(px(26.))
            .icon(IconName::RefreshCw)
            .disabled(self.busy)
            .accessibility_label(format!("刷新检测 {title}"))
            .tooltip(format!("刷新检测 {title}"))
            .on_click(cx.listener(move |s, _, _, cx| {
                s.select(&refresh_id, cx);
                s.detect(cx);
                cx.stop_propagation();
            }));
        let (version, status_color) = version_state(agent, cx);
        let content = v_flex()
            .w_full()
            .gap_2p5()
            .min_w_0()
            .child(
                h_flex()
                    .items_start()
                    .justify_between()
                    .gap_2()
                    .child(identity)
                    .child(refresh),
            )
            .when(!profile(agent)["description"].is_null(), |v| {
                v.child(
                    div()
                        .text_xs()
                        .line_height(rems(1.25))
                        .text_color(c.muted_fg)
                        .child(
                            profile(agent)["description"]
                                .as_str()
                                .unwrap_or_default()
                                .to_owned(),
                        ),
                )
            })
            .child(
                h_flex()
                    .gap_3()
                    .justify_between()
                    .border_t_1()
                    .border_color(c.border)
                    .pt_2()
                    .text_size(rems(0.6875))
                    .line_height(rems(1.5))
                    .child(
                        div()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(c.foreground.opacity(0.8))
                            .child(
                                agent["installed_version"]
                                    .as_str()
                                    .unwrap_or("未安装")
                                    .to_owned(),
                            ),
                    )
                    .child(
                        div()
                            .text_color(status_color)
                            .font_weight(FontWeight::MEDIUM)
                            .child(version),
                    ),
            );
        gpui_kit::base::Button::new(("agent-card", index))
            .accessibility_label(title)
            .selected(selected)
            .hover(move |v| v.border_color(c.primary.opacity(0.45)))
            .active(move |v| v.bg(c.panel.blend(c.primary.opacity(0.08))))
            .focus_visible(move |v| v.border_color(c.primary))
            .flex()
            .items_stretch()
            .w_full()
            .p_3()
            .rounded(rems(0.625))
            .border_1()
            .border_color(if selected {
                c.primary.opacity(0.6)
            } else {
                c.border
            })
            .bg(if selected {
                c.panel.blend(c.primary.opacity(0.05))
            } else {
                c.panel
            })
            .child(content)
            .on_click(cx.listener(move |s, _, _, cx| s.select(&id, cx)))
            .on_drop(cx.listener(move |s, drag: &DragAgent, w, cx| {
                s.move_agent((&drag.id, &target), w, cx)
            }))
    }
    fn move_agent(
        &mut self,
        (source, target): (&str, &str),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy || source == target {
            return;
        }
        let mut order: Vec<_> = self
            .agents
            .iter()
            .filter(|a| key(a) != "codex")
            .map(|a| key(a).to_owned())
            .collect();
        let (Some(from), Some(to)) = (
            order.iter().position(|id| id == source),
            order.iter().position(|id| id == target),
        ) else {
            return;
        };
        let value = order.remove(from);
        order.insert(to, value);
        let mut visible=order.into_iter();
        let complete: Vec<_>=self.agents.iter().map(|a|{
            if key(a)=="codex" {key(a).to_owned()} else {visible.next().expect("visible slot")}
        }).collect();
        self.operate("acp_reorder_agents", json!({"agentTypes":complete}), w, cx);
    }
}
pub(super) fn agent_icon(key: &str, side: f32, container: f32, cx: &App) -> Div {
    let c = Colors::get(cx);
    h_flex()
        .size(px(container))
        .justify_center()
        .flex_shrink_0()
        .rounded_md()
        .border_1()
        .border_color(c.border)
        .bg(c.background)
        .children(crate::agent_glyph::image(key).map(|image| img(image).size(px(side))))
}
