use super::*;
use crate::sidebar_controls::icon;

impl Detail {
    pub(super) fn plan_view(&self, cx: &Context<Self>) -> Div {
        let Some(plan) = &self.confirmation else { return div() };
        let heading = self.plan_heading(plan, cx);
        let body = if plan.done {
            v_flex()
                .gap_4()
                .child("安装完成")
                .child(self.completed_actions(plan, cx))
        } else if self.installing {
            self.progress_view(cx)
        } else {
            self.confirmation_body(plan, cx)
        };
        v_flex().w_full().min_w_0().min_h_0().child(heading).child(
            div()
                .id("install-plan-body")
                .min_h_0()
                .overflow_y_scroll()
                .p_4()
                .text_sm()
                .child(body),
        )
    }

    fn dismiss_plan(&self, w: &mut Window, cx: &mut App) {
        if let Some(modal) = &self.install_modal {
            NativeDialog::dismiss(modal, w, cx);
        }
    }

    fn confirmation_body(&self, plan: &Plan, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let count = self.install_targets().len();
        let blocked = plan.with_skills && count == 0;
        let label = if plan.error.is_some() {
            "重试"
        } else if plan.connectors {
            "安装插件"
        } else {
            "安装并启用"
        };
        v_flex()
            .gap_4()
            .child(self.metrics(count, cx))
            .when(plan.connectors, |body| {
                body.child(
                    div()
                        .border_l_2()
                        .border_color(rgb(0xf59e0b).opacity(0.5))
                        .bg(rgb(0xf59e0b).opacity(0.05))
                        .px_3()
                        .py_2()
                        .text_xs()
                        .text_color(c.muted_fg)
                        .child("插件中的连接器会添加到“连接器”，但默认全局关闭，不会自动启用。"),
                )
            })
            .when(plan.with_skills, |body| body.child(self.target_status(count, cx)))
            .when_some(plan.error.as_ref(), |v, e| {
                v.child(div().text_color(c.danger()).child(e.clone()))
            })
            .child(
                h_flex().justify_end().child(
                    Button::new("confirm-market-install")
                        .primary()
                        .h_8()
                        .px_3()
                        .rounded_full()
                        .label(label)
                        .disabled(blocked)
                        .on_click(cx.listener(|s, _, _, cx| s.start_install(cx))),
                ),
            )
    }

    fn metrics(&self, count: usize, cx: &App) -> Div {
        let c = Colors::get(cx);
        let data = self.data.as_ref().unwrap_or(&Value::Null);
        let version = &data["currentVersion"];
        let bytes = [
            &version["artifactSize"],
            &version["artifact_size"],
            &version["artifact"]["artifactSize"],
        ]
        .into_iter()
        .find(|v| v.is_number())
        .unwrap_or(&version["packageSize"]);
        let deps = version["dependencies"].as_array().map_or(0, Vec::len);
        let metrics = [
            ("下载大小", view::size(bytes)),
            ("依赖", deps.to_string()),
            ("启用目标", count.to_string()),
        ];
        h_flex()
            .gap_3()
            .border_b_1()
            .border_color(c.border)
            .pb_3()
            .text_xs()
            .children(metrics.into_iter().map(|(name, value)| {
                v_flex()
                    .flex_1()
                    .gap_1()
                    .child(div().text_size(px(10.)).text_color(c.muted_fg).child(name))
                    .child(div().font_weight(FontWeight::MEDIUM).child(value))
            }))
    }

    fn target_status(&self, count: usize, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let row = h_flex().gap_3().text_xs().text_color(c.muted_fg);
        match self.agents.as_ref() {
            None => row.h_20().justify_center().child("正在读取已安装的智能体…"),
            Some(Err(_)) => row.child(
                Button::new("targets-retry")
                    .outline()
                    .rounded_full()
                    .label("加载失败，重试")
                    .on_click(cx.listener(|s, _, _, cx| s.read_agents(cx))),
            ),
            Some(Ok(_)) if count == 0 => row
                .min_h_20()
                .border_y_1()
                .border_color(c.border)
                .py_3()
                .child(Icon::from(IconName::Bot).size_4())
                .child("请先安装并启用至少一个智能体。"),
            Some(Ok(_)) => row
                .border_y_1()
                .border_color(c.border)
                .py_3()
                .child("自动识别内核及版本，默认安装到所有已安装且已启用的内核。"),
        }
    }

    fn completed_actions(&self, plan: &Plan, cx: &Context<Self>) -> Div {
        h_flex()
            .flex_wrap()
            .justify_end()
            .gap_2()
            .child(
                Button::new("installed-done")
                    .outline()
                    .h_8()
                    .rounded_full()
                    .label("完成")
                    .on_click(cx.listener(|s, _, w, cx| s.dismiss_plan(w, cx))),
            )
            .child(
                Button::new("use-installed")
                    .primary()
                    .h_8()
                    .rounded_full()
                    .label("用于当前对话")
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.dismiss_plan(w, cx);
                        s.proceed(true, w, cx);
                    })),
            )
            .when(plan.connectors, |v| {
                v.child(
                    Button::new("installed-connectors")
                        .outline()
                        .h_8()
                        .rounded_full()
                        .label("前往连接器")
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.dismiss_plan(w, cx);
                            s.close(w, cx);
                            let _ = s.market.update(cx, |m, cx| m.change_section("connectors", w, cx));
                        })),
                )
            })
    }
    fn plan_heading(&self, plan: &Plan, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        h_flex()
            .gap_3()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(c.border)
            .child(
                h_flex()
                    .size_8()
                    .justify_center()
                    .rounded(px(8.))
                    .bg(c.primary.opacity(0.1))
                    .child(icon(include_bytes!("../assets/sidebar/PackageCheck.svg"), 16.).text_color(c.primary)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(self.item.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(c.muted_fg)
                            .child(format!("v{}", plan.version)),
                    ),
            )
            .when(!self.installing, |v| {
                v.child(
                    Button::new("close-install-plan")
                        .ghost()
                        .rounded_full()
                        .size_8()
                        .icon(icon(include_bytes!("../assets/dialog/X.svg"), 16.))
                        .accessibility_label("关闭安装计划")
                        .tooltip("关闭")
                        .on_click(cx.listener(|s, _, w, cx| s.dismiss_plan(w, cx))),
                )
            })
    }
}
