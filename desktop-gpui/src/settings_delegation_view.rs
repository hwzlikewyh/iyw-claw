use super::*;
use gpui_kit::{assets::IconName, component::Icon};

const CACHE_HINT: &str = "运行中委托会话已完成子智能体结果的内存缓存，仅在该会话运行期间保留，会话结束后自动清除。超出此预算时优先从内存中丢弃最旧的结果（仍可在子智能体自己的会话中查看）；0 表示不限（会话结束后仍会清除）。";

impl General {
    pub(super) fn delegation_view(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let disabled = self.loading || self.saving || self.locked() || self.delegation.is_null();
        let enabled = self.delegation["enabled"] == true;
        let mut body = v_flex()
            .w_full()
            .p_4()
            .gap_4()
            .rounded(rems(0.875))
            .border_1()
            .border_color(c.border)
            .bg(c.panel)
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Icon::from(IconName::Bubbles)
                            .size_4()
                            .text_color(c.muted_fg),
                    )
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("多智能体协同"),
                    ),
            )
            .child(
                form::status("允许活跃的智能体把子任务委托给其他智能体。", false, cx)
                    .text_xs()
                    .line_height(rems(1.25)),
            );
        if self.locked() {
            body = body.child(form::status(
                "此功能已由管理员关闭，无法在此开启。",
                true,
                cx,
            ));
        } else if self.delegation["effective"]["source"] == "org_policy" {
            body = body.child(form::status(
                "此开关由组织策略管理，当前值来自组织配置。",
                false,
                cx,
            ));
        }
        let content = if self.defaults_tab {
            self.defaults_view(disabled || !enabled, cx)
        } else {
            self.general_delegation(disabled, cx)
        };
        body.child(
            v_flex()
                .gap_2()
                .items_start()
                .child(self.delegation_tabs(cx))
                .child(div().w_full().pt_2().child(content)),
        )
        .child(
            h_flex().justify_end().pt_2().child(
                Button::new("save-delegation")
                    .primary()
                    .h_8()
                    .px_3()
                    .text_sm()
                    .line_height(rems(1.25))
                    .rounded(px(26.))
                    .label(if self.saving {
                        "保存中…"
                    } else {
                        "保存"
                    })
                    .disabled(self.loading || self.saving || self.delegation.is_null())
                    .on_click(cx.listener(|s, _, w, cx| s.save_remote(None, w, cx))),
            ),
        )
    }
    fn delegation_tabs(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut tabs = h_flex().h_9().p(px(3.)).rounded(px(26.)).bg(c.muted);
        for (selected, label) in [(false, "通用"), (true, "子智能体配置")] {
            let active = self.defaults_tab == selected;
            tabs = tabs.child(
                gpui_kit::base::Button::new(label)
                    .accessibility_label(label)
                    .role(Role::Tab)
                    .selected(active)
                    .flex()
                    .items_center()
                    .justify_center()
                    .h_full()
                    .px_2()
                    .rounded(rems(0.875))
                    .text_sm()
                    .line_height(rems(1.25))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.foreground.opacity(if active { 1. } else { 0.6 }))
                    .child(label)
                    .when(active, |b| b.bg(c.background))
                    .hover(move |s| s.text_color(c.foreground))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.defaults_tab = selected;
                        if selected {
                            s.load_default_models(cx);
                        }
                        cx.notify();
                    })),
            );
        }
        tabs
    }
    fn general_delegation(&self, disabled: bool, cx: &Context<Self>) -> Div {
        let enabled = self.delegation["enabled"] == true;
        let toggle = Switch::new("delegation-enabled")
            .accessibility_label("启用委托")
            .checked(enabled)
            .disabled(disabled)
            .on_click(cx.listener(|s, value: &bool, _, cx| {
                s.delegation["enabled"] = (*value).into();
                cx.notify();
            }));
        v_flex()
            .gap_4()
            .child(delegation_row(
                "启用委托",
                "关闭后，delegate_to_agent 工具会从智能体的 MCP 工具清单中隐藏。",
                toggle,
                cx,
            ))
            .child(delegation_row(
                "最大委托深度",
                "允许范围：1–8。限制委托链（根 → 子 → 孙 …）的最大递归深度。",
                Input::new(&self.depth).bg(cx.theme().input.opacity(0.3))
                    .w(rems(7.))
                    .h_9()
                    .rounded(px(26.))
                    .disabled(disabled || !enabled)
                    .aria_label("最大委托深度"),
                cx,
            ))
            .child(delegation_row(
                "已完成结果缓存（MB）",
                CACHE_HINT,
                Input::new(&self.cache).bg(cx.theme().input.opacity(0.3))
                    .w(rems(7.))
                    .h_9()
                    .rounded(px(26.))
                    .disabled(disabled || !enabled)
                    .aria_label("已完成结果缓存"),
                cx,
            ))
    }
}
fn delegation_row(title: &str, hint: &str, control: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .w_full()
        .gap_3()
        .justify_between()
        .child(
            v_flex()
                .min_w_0()
                .flex_1()
                .gap_1()
                .child(
                    div()
                        .text_sm()
                        .line_height(rems(1.25))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.to_owned()),
                )
                .child(
                    form::status(hint, false, cx)
                        .text_xs()
                        .line_height(rems(1.)),
                ),
        )
        .child(div().flex_shrink_0().child(control))
}
