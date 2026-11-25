use super::appearance_page::{description, section, segment, segments, title};
use super::*;
use crate::display_preferences::{Display, ProcessMode, ResponseStyle};
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{switch::Switch, Disableable},
};

impl Settings {
    pub(super) fn change_display(
        &self,
        edit: impl FnOnce(&mut Display),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut display = Display::current(cx);
        edit(&mut display);
        let _ = self
            .workspace
            .update(cx, |s, cx| s.update_display(display, w, cx));
        cx.notify();
    }
    pub(super) fn conversation_appearance(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let d = Display::current(cx).conversation;
        let mut styles = segments(c);
        for (style, label) in [
            (ResponseStyle::Concise, "简洁"),
            (ResponseStyle::Standard, "标准"),
            (ResponseStyle::Detailed, "详尽"),
        ] {
            styles = styles.child(
                segment(label, style == d.response_style, c, cx)
                    .child(label)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.change_display(|p| p.conversation.response_style = style, w, cx)
                    })),
            );
        }
        let mut modes = v_flex().gap_1();
        for (mode, label) in [
            (ProcessMode::Minimal, "收起记录"),
            (ProcessMode::Summary, "关键步骤"),
            (ProcessMode::Full, "全部步骤"),
        ] {
            modes = modes.child(
                Button::new(label)
                    .accessibility_label(label)
                    .selected(d.mode == mode)
                    .flex()
                    .items_center()
                    .justify_start()
                    .gap_3()
                    .h_9()
                    .text_sm()
                    .child(
                        div()
                            .size(rems(0.875))
                            .rounded_full()
                            .border_1()
                            .border_color(c.border)
                            .when(d.mode == mode, |v| v.border_4().border_color(c.primary)),
                    )
                    .child(label)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.change_display(|p| p.conversation.mode = mode, w, cx)
                    })),
            );
        }
        let example=match d.response_style {
            ResponseStyle::Concise=>"已找到入口，空响应与流式分片的检查通过。",
            ResponseStyle::Standard=>"已找到请求结果的提取入口，并检查空响应与流式分片。相关边界已核对，结果可以完整展示。",
            ResponseStyle::Detailed=>"已沿请求、解析与渲染三个环节核对数据结构。空响应使用独立分支，流式分片先合并再提取字段；相关边界均已检查。",
        };
        let preview = v_flex()
            .p_4()
            .gap_3()
            .rounded(px(10.))
            .border_1()
            .border_color(c.border)
            .bg(c.muted.opacity(0.2))
            .child(description("效果预览", c))
            .child(description(
                if d.mode == ProcessMode::Minimal {
                    "执行记录"
                } else {
                    "已执行 2 项操作"
                },
                c,
            ))
            .when(d.mode == ProcessMode::Full, |v| {
                v.child(
                    div()
                        .w(relative(0.75))
                        .h(rems(0.375))
                        .rounded_full()
                        .bg(c.muted),
                )
                .child(div().w_1_2().h(rems(0.375)).rounded_full().bg(c.muted))
            })
            .child(title("正在核对提取结果").text_color(c.primary))
            .child(div().text_sm().child(example));
        let body = v_flex()
            .p_4()
            .gap_3()
            .child(title("回答风格"))
            .child(styles)
            .child(description("影响最终回复的组织方式；不会删减必要信息。", c))
            .child(title("执行过程").pt_4().border_t_1().border_color(c.border))
            .child(modes)
            .child(description("只决定思考与工具调用在对话中的展开方式。", c))
            .child(preview)
            .child(self.display_switch(
                (
                    "完成后收起整轮过程",
                    "只保留最终总结和成果，点击执行过程可查看详情。",
                ),
                d.collapse_completed_turn,
                cx,
            ))
            .child(self.display_switch(
                ("失败时自动展开", "错误发生时自动展开执行记录。"),
                d.auto_open_errors,
                cx,
            ));
        section(
            "回复与过程",
            "分别控制智能体的回答风格和执行过程显示。",
            IconName::MessageSquareMore,
            body,
            c,
        )
    }
    fn display_switch(
        &self,
        (label, hint): (&'static str, &'static str),
        on: bool,
        cx: &Context<Self>,
    ) -> Div {
        let c = Colors::get(cx);
        h_flex()
            .justify_between()
            .py_3()
            .gap_3()
            .border_t_1()
            .border_color(c.border)
            .child(v_flex().child(title(label)).child(description(hint, c)))
            .child(
                Switch::new(label)
                    .accessibility_label(label)
                    .checked(on)
                    .on_click(cx.listener(move |s, on, w, cx| {
                        s.change_display(
                            |display| {
                                if label == "完成后收起整轮过程" {
                                    display.conversation.collapse_completed_turn = *on
                                } else {
                                    display.conversation.auto_open_errors = *on
                                }
                            },
                            w,
                            cx,
                        )
                    })),
            )
    }
    pub(super) fn refresh_intelligent_ui(&mut self, change: Option<bool>, cx: &mut Context<Self>) {
        if self.intelligent_pending {
            return;
        }
        let api = self.api.clone();
        self.intelligent_pending = true;
        self.intelligent_error = None;
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let value: serde_json::Value = match change {
                        Some(enabled) => api.call(
                            "set_intelligent_ui_settings",
                            serde_json::json!({"settings":{"enabled":enabled}}),
                        ),
                        None => api.call("get_intelligent_ui_settings", serde_json::json!({})),
                    }?;
                    value["enabled"]
                        .as_bool()
                        .ok_or_else(|| "服务返回了无效的智能界面配置".to_string())
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.intelligent_pending = false;
                match result {
                    Ok(enabled) => s.intelligent_ui = Some(enabled),
                    Err(error) => s.intelligent_error = Some(error),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn intelligent_appearance(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let body = v_flex()
            .p_4()
            .gap_2()
            .child(
                h_flex()
                    .justify_between()
                    .gap_4()
                    .child(
                        v_flex()
                            .child(title("开启 Intelligent UI"))
                            .child(description(
                                "对本机或服务器的所有会话生效，立即应用；关闭后保留已保存的选择。",
                                c,
                            )),
                    )
                    .child(
                        Switch::new("ui-settings-enabled")
                            .accessibility_label("开启 Intelligent UI")
                            .checked(self.intelligent_ui.unwrap_or(false))
                            .disabled(
                                self.intelligent_pending
                                    || self.intelligent_ui.is_none()
                                    || self.intelligent_error.is_some(),
                            )
                            .on_click(cx.listener(|s, value, _, cx| {
                                s.refresh_intelligent_ui(Some(*value), cx)
                            })),
                    ),
            )
            .when_some(self.intelligent_error.clone(), |s, e| {
                s.child(
                    h_flex()
                        .gap_2()
                        .text_xs()
                        .text_color(c.danger())
                        .child(e)
                        .child(
                            Button::new("intelligent-retry")
                                .accessibility_label("重试读取智能界面设置")
                                .child("重试")
                                .on_click(
                                    cx.listener(|s, _, _, cx| s.refresh_intelligent_ui(None, cx)),
                                ),
                        ),
                )
            });
        section(
            "智能交互界面",
            "在对话中呈现可交互的结果、表单、图表与图解。",
            IconName::LayoutDashboard,
            body,
            c,
        )
    }
}
