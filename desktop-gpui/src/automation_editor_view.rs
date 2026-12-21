use super::*;
impl Editor {
    pub(super) fn button(
        &self,
        key: &'static str,
        label: &str,
        cx: &Context<Self>,
    ) -> gpui_kit::base::Button {
        let c = Colors::get(cx);
        gpui_kit::base::Button::new(key)
            .accessibility_label(label.to_owned())
            .flex()
            .items_center()
            .justify_center()
            .h(px(32.))
            .px_3()
            .rounded_full()
            .text_xs()
            .text_color(c.foreground)
            .hover(move |s| s.bg(c.muted))
            .focus_visible(move |v| v.shadow(vec![
                BoxShadow::new(px(0.), px(0.), c.primary.opacity(0.4)).spread_radius(px(2.)),
            ]))
            .active(move |v| v.bg(c.primary.opacity(0.14)))
            .styles(|style| style.disabled(|v| v.opacity(0.5)))
            .disabled(self.busy)
            .child(text(label.to_owned()))
    }
    fn editor_body(&self, cx: &Context<Self>) -> Div {
        let agents = self
            .agents
            .iter()
            .filter(|a| a.enabled)
            .map(|a| {
                (
                    a.agent_type.clone(),
                    crate::session_manager::builtin_name(&a.agent_type)
                        .unwrap_or("智能体")
                        .to_owned(),
                )
            })
            .collect();
        v_flex()
            .min_w_0().w_full()
            .gap_4()
            .child(
                Input::new(&self.name)
                    .aria_label("自动化名称")
                    .disabled(self.busy)
                    .text_lg(),
            )
            .children(self.target_picker(cx))
            .when(self.target.is_none(),|v|v.child(self.selector(("agent", "智能体"), (&self.agent, agents), cx)))
            .child(
                div().min_h(px(160.)).child(
                    Textarea::new(&self.prompt)
                        .aria_label("任务内容")
                        .disabled(self.busy),
                ),
            )
            .when(self.target.is_none(),|v|v.child(self.config_view(cx)))
            .child(self.target_view(cx))
    }
    fn target_choices(&self) -> (Vec<(String, String)>, Vec<(String, String)>) {
        let mut folders = vec![(String::new(), "任务专属文件夹".into())];
        folders.extend(
            self.folders
                .iter()
                .filter(|f| f["kind"] != "chat")
                .map(|f| (id(f).to_string(), s(f, "name").to_owned())),
        );
        let mut channels = vec![(String::new(), "不发送通知".into())];
        channels.extend(
            self.channels
                .iter()
                .filter(|c| c["enabled"] == true || c["id"].as_i64() == self.channel.map(i64::from))
                .map(|c| {
                    (
                        id(c).to_string(),
                        format!(
                            "{} · {}",
                            s(c, "name"),
                            if c["runtime_status"] == "connected" {
                                "已连接"
                            } else {
                                "离线"
                            }
                        ),
                    )
                }),
        );
        (folders, channels)
    }
    fn target_view(&self, cx: &Context<Self>) -> Div {
        let (folders, channels) = self.target_choices();
        v_flex()
            .gap_3()
            .when(self.target.is_none(),|v|v.child(text("执行位置"))
            .child(self.selector(
                ("folder", "目标文件夹"),
                (
                    &self.folder.map(|v| v.to_string()).unwrap_or_default(),
                    folders,
                ),
                cx,
            ))
            .child(div().text_xs().child(text(if self.folder.is_some() {
                "任务将在所选项目中执行。"
            } else {
                "为这项任务使用独立的受管工作目录。"
            })))
            )
            .child(text("任务完成通知"))
            .child(self.selector(
                ("channel", "通知渠道"),
                (
                    &self.channel.map(|v| v.to_string()).unwrap_or_default(),
                    channels,
                ),
                cx,
            ))
            .child(
                self.button("refresh-editor-options", "刷新选项", cx)
                    .on_click(cx.listener(|s, _, _, cx| {s.load_targets(cx);s.load_options(cx);})),
            )
    }
}
impl Render for Editor {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let left = self.editor_body(cx);
        let right = self.schedule_view(cx);
        let width = self.page.upgrade().map_or(w.viewport_size().width, |p| p.read(cx).width);
        let columns = div().grid().grid_cols(if width < w.rem_size() * 55. { 1 } else { 2 });
        div()
            .id("automation-editor-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(1024.))
                    .gap_6()
                    .p_5()
                    .child(
                        self.button("cancel-edit", "返回定时任务", cx)
                            .flex_row_reverse().gap_1p5()
                            .child(gpui_kit::component::Icon::from(gpui_kit::assets::IconName::ArrowLeft).size_4())
                            .on_click(cx.listener(|s, _, _, cx| s.close(cx))),
                    )
                    .child(columns.w_full().gap_6().items_start().child(left).child(right))
                    .when_some(self.error.clone(), |v, e| {
                        v.child(div().text_color(c.danger()).child(text(e)))
                    })
                    .child(
                        h_flex()
                            .border_t_1().border_color(c.border).pt_5()
                            .justify_end()
                            .gap_2()
                            .child(
                                self.button("cancel-automation-editor", "取消", cx)
                                    .on_click(cx.listener(|s, _, _, cx| s.close(cx))),
                            )
                            .child(
                                self.button(
                                    "save-automation",
                                    if self.busy { "保存中…" } else { "保存" },
                                    cx,
                                )
                                .bg(c.primary)
                                .hover(move |v| v.bg(c.primary.opacity(0.86)))
                                .active(move |v| v.bg(c.primary.opacity(0.75)))
                                .text_color(white())
                                .disabled(self.busy || self.loading || (self.target.is_some() && self.bot_agent().is_none()))
                                .on_click(cx.listener(|s, _, _, cx| s.save(cx))),
                            ),
                    ),
            )
    }
}
