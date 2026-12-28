use super::*;

impl Automations {
    fn history_task(&self, run: &Value, cx: &Context<Self>) -> gpui_kit::base::Button {
        let task_id = run["automation_id"].as_i64().unwrap_or_default() as i32;
        let task = self.tasks.iter().find(|t| id(t) == task_id);
        let name = self
            .button(
                "run-task",
                task.map(|t| s(t, "name")).unwrap_or("任务已删除"),
                cx,
            )
            .px_0()
            .justify_start()
            .disabled(task.is_none() || self.busy)
            .on_click(
                cx.listener(move |s, _, w, cx| s.change_screen(Screen::Detail(task_id), w, cx)),
            );
        name
    }
    fn history_cells(&self, run: &Value, cx: &Context<Self>) -> [AnyElement; 7] {
        let (state, color) = status(run);
        let name = self.history_task(run, cx);
        let triggered = match s(run, "trigger") {
            "schedule" => "按计划",
            "retry" => "补跑",
            _ => "手动",
        };
        let notification = match s(run, "notification_status") {
            "sent" => "已发送",
            "failed" => "发送失败",
            "sending" => "发送中",
            "pending" | "queued" => "等待发送",
            _ => "—",
        };
        let cells = [
            name.into_any_element(),
            div()
                .text_color(rgb(color))
                .child(text(state))
                .into_any_element(),
            text(triggered).into_any_element(),
            text(date(if run["started_at"].is_null() {
                &run["created_at"]
            } else {
                &run["started_at"]
            }))
            .into_any_element(),
            text(duration(run)).into_any_element(),
            text(notification).into_any_element(),
            self.run_actions(run, cx).into_any_element(),
        ];
        cells
    }
    fn history_heading(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let widths = WIDTHS;
        let mut heading = h_flex()
            .text_size(px(11.))
            .text_color(c.muted_fg)
            .bg(c.muted.opacity(0.4));
        for (label, width) in [
            "名称",
            "执行状态",
            "触发方式",
            "运行时间",
            "耗时",
            "完成通知",
            "操作",
        ]
        .iter()
        .zip(widths)
        {
            heading = heading.child(cell(width, text(*label).into_any_element()));
        }
        heading
    }
    pub(super) fn history_table(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let widths = WIDTHS;
        let heading = self.history_heading(cx);
        let mut table = v_flex().min_w_0().w_full().child(heading);
        for run in &self.runs {
            let cells = self.history_cells(run, cx);
            let mut row = h_flex()
                .id(("automation-table-run", id(run) as usize))
                .items_center()
                .text_xs()
                .border_t_1()
                .border_color(c.border)
                .hover(move |v| v.bg(c.muted.opacity(0.4)));
            for (content, width) in cells.into_iter().zip(widths) {
                row = row.child(cell(width, content));
            }
            table = table.child(row).when_some(run["error"].as_str(), |v, e| {
                v.child(
                    div()
                        .px_4()
                        .pb_3()
                        .text_xs()
                        .text_color(c.danger())
                        .child(text(labels::run_error(e))),
                )
            });
        }
        div()
            .id("automation-history-table")
            .w_full()
            .overflow_x_scroll()
            .border_1()
            .border_color(c.border)
            .rounded(px(9.))
            .bg(c.background)
            .child(table)
    }
}

const WIDTHS: [f32; 7] = [0.13, 0.12, 0.13, 0.20, 0.08, 0.14, 0.20];
fn cell(width: f32, content: AnyElement) -> Div {
    div()
        .w(relative(width))
        .min_w_0()
        .px(px(17.))
        .py(px(14.))
        .child(content)
}
