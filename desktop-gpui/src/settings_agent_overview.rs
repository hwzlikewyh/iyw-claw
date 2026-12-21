use super::*;
use gpui_kit::component::{ActiveTheme, Icon};

impl Agents {
    pub(super) fn overview(&self, agent: &Value, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let installed = agent["installed_version"]
            .as_str()
            .is_some_and(|v| !v.is_empty());
        let enabled = installed && agent["enabled"] == true;
        let title = name(agent);
        let identity = h_flex()
            .gap_3()
            .min_w_0()
            .child(agent_icon(key(agent), 28., 44., cx))
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        div()
                            .text_base()
                            .line_height(rems(1.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title.clone()),
                    )
                    .child(
                        form::status(&label(&["overview", "managedBySdk"]), false, cx)
                            .text_xs()
                            .line_height(rems(1.))
                            .mt_0p5(),
                    ),
            );
        let toggle = h_flex()
            .gap_2()
            .child(
                form::status(self.install_label(agent, enabled), false, cx)
                    .text_xs()
                    .line_height(rems(1.)),
            )
            .child(
                Switch::new("agent-enabled")
                    .accessibility_label(format!("{title} 启用"))
                    .checked(enabled)
                    .disabled(self.busy || !installed)
                    .on_click(cx.listener(|s, value, w, cx| s.toggle(*value, w, cx))),
            );
        let mut body = v_flex()
            .p_4()
            .px_5()
            .border_b_1()
            .border_color(c.border)
            .child(
                h_flex()
                    .items_start()
                    .justify_between()
                    .gap_4()
                    .child(identity)
                    .child(toggle),
            );
        let profile = profile(agent);
        if let Some(description) = profile["description"].as_str() {
            body = body
                .child(
                    div()
                        .mt_3()
                        .max_w(rems(48.))
                        .text_sm()
                        .line_height(rems(1.5))
                        .text_color(c.muted_fg)
                        .child(description.to_owned()),
                )
                .child(
                    h_flex().mt_3().flex_wrap().gap_1p5().children(
                        ["primary", "secondary", "tertiary"]
                            .into_iter()
                            .filter_map(|key| profile["strengths"][key].as_str())
                            .map(|strength| {
                                h_flex()
                                    .gap_1()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_full()
                                    .bg(cx.theme().secondary)
                                    .text_size(rems(0.6875))
                                    .line_height(rems(1.5))
                                    .child(Icon::from(IconName::Sparkles).size_3())
                                    .child(strength.to_owned())
                            }),
                    ),
                );
        }
        body.child(self.overview_versions(agent, cx))
    }
    fn overview_versions(&self, agent: &Value, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let (status, tone) = version_state(agent, cx);
        let fields = [
            (
                "当前版本",
                agent["installed_version"].as_str().unwrap_or("未安装"),
            ),
            (
                "最新版本",
                agent["registry_version"].as_str().unwrap_or("暂不可用"),
            ),
            ("版本状态", status),
        ];
        let values = h_flex()
            .gap_3()
            .children(
                fields
                    .into_iter()
                    .enumerate()
                    .map(|(index, (title, value))| {
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                form::status(title, false, cx)
                                    .text_size(rems(0.6875))
                                    .line_height(rems(1.5)),
                            )
                            .child(
                                div()
                                    .mt_1()
                                    .text_sm()
                                    .line_height(rems(1.25))
                                    .font_weight(FontWeight::MEDIUM)
                                    .when(index < 2, |v| {
                                        v.font_family(cx.theme().mono_font_family.clone())
                                    })
                                    .when(index == 2, |v| v.text_color(tone))
                                    .child(value.to_owned()),
                            )
                    }),
            );
        let installed = agent["installed_version"]
            .as_str()
            .is_some_and(|v| !v.is_empty());
        let mut actions = h_flex().flex_wrap().gap_1p5().child(
            Button::new("detect-agent")
                .ghost()
                .size_8()
                .rounded(px(26.))
                .icon(IconName::RefreshCw)
                .accessibility_label(format!("刷新检测 {}", name(agent)))
                .tooltip(format!("刷新检测 {}", name(agent)))
                .disabled(self.busy)
                .on_click(cx.listener(|s, _, _, cx| s.detect(cx))),
        );
        if let Some((action,icon))=self.install_action(agent,cx) {
            actions=actions.child(Button::new("repair-agent-version").outline().h_8().px_3()
                .rounded(px(26.)).icon(icon).label(action).disabled(self.busy || self.loading || self.loading_version)
                .on_click(cx.listener(|s,_,w,cx|s.install_selected(w,cx))));
        }
        if installed {
            actions = actions.child(
                Button::new("uninstall-agent")
                    .ghost()
                    .h_8()
                    .px_3()
                    .text_sm()
                    .line_height(rems(1.25))
                    .rounded(px(26.))
                    .icon(IconName::Trash)
                    .label("卸载")
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, w, cx| s.uninstall(w, cx))),
            );
        }
        v_flex()
            .mt_4()
            .pt_3()
            .gap_3()
            .border_t_1()
            .border_color(c.border)
            .child(values)
            .child(actions)
            .children(self.install_progress(cx))
    }
}
