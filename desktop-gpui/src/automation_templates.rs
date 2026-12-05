use super::*;
impl Automations {
    pub(super) fn open_gallery(&mut self, cx: &mut Context<Self>) {
        self.screen = Screen::Gallery;
        let api = self.api.clone();
        cx.spawn(async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Vec<Value>>("automation_template_list", json!({})) })
                .await;
            let _ = owner.update(cx, |s, cx| {
                match result {
                    Ok(items) => s.templates = items,
                    Err(e) => s.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn template_card(
        &self,
        (index, template): (usize, &Value),
        labels: &Value,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let c = Colors::get(cx);
        let label = labels["Automations"][s(template, "title_key")]
            .as_str()
            .unwrap_or("自动化模板")
            .to_owned();
        let description = labels["Automations"][s(template, "description_key")]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let template = template.clone();
        gpui_kit::base::Button::new(("automation-template", index))
            .accessibility_label(label.clone())
            .flex()
            .flex_col()
            .items_start()
            .justify_start()
            .p_4()
            .gap_3()
            .rounded(px(10.))
            .border_1()
            .border_color(c.border)
            .bg(c.background)
            .child(text(label.clone()))
            .child(
                div()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(text(description)),
            )
            .on_click(cx.listener(move |s, _, w, cx| {
                s.edit(
                    Some(json!({
                        "name":label,"cron":template["cron"],"agent_type":"claude_code",
                        "config":{"display_text":template["prompt"],"config_values":{}}
                    })),
                    w,
                    cx,
                )
            }))
    }
    pub(super) fn gallery_view(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut grid = div()
            .grid()
            .grid_cols(if w.viewport_size().width < px(900.) {
                1
            } else {
                3
            })
            .gap_3()
            .child(
                self.button("blank-automation", "＋ 从空白任务开始", cx)
                    .h(px(144.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(c.border)
                    .on_click(cx.listener(|s, _, w, cx| s.edit(None, w, cx))),
            );
        let labels: Value =
            serde_json::from_str(include_str!("../../src/i18n/messages/zh-CN.json"))
                .unwrap_or_default();
        for (index, template) in self.templates.iter().enumerate() {
            grid = grid.child(self.template_card((index, template), &labels, cx));
        }
        v_flex()
            .gap_5()
            .child(
                self.button("back-gallery", "← 返回定时任务", cx)
                    .on_click(cx.listener(|s, _, w, cx| s.change_screen(Screen::Tasks, w, cx))),
            )
            .child(div().text_xl().child(text("新建自动化")))
            .child(grid)
    }
}
