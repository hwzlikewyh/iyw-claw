use super::*;
#[path = "automation_record_labels.rs"]
mod labels;
pub(super) use labels::{date, schedule};
use labels::{duration, notification, status};
#[path = "automation_history_table.rs"]
mod table;

impl Automations {
    fn retryable(&self, run: &Value) -> bool {
        run["status"] == "failed"
            && run["retry_run_id"].is_null()
            && self
                .tasks
                .iter()
                .find(|t| t["id"] == run["automation_id"])
                .is_some_and(|t| t["last_run_status"] != "running")
    }
    fn retry_batch_button(&self, cx: &Context<Self>) -> gpui_kit::base::Button {
        let ids: Vec<_> = self
            .runs
            .iter()
            .filter(|r| self.retryable(r))
            .map(id)
            .collect();
        self.button("retry-failed-runs", "补跑失败任务", cx)
            .flex_row_reverse().gap_1p5()
            .border_1().border_color(Colors::get(cx).border)
            .child(gpui_kit::component::Icon::from(gpui_kit::assets::IconName::RotateCw).size_3p5())
            .disabled(self.busy || ids.is_empty())
            .on_click(cx.listener(move |s, _, w, cx| {
                s.confirm(
                    (
                        "automation_retry_runs",
                        json!({"runIds":ids}),
                        "选择本页需要补跑的失败记录，将使用当前任务配置执行。".into(),
                    ),
                    w,
                    cx,
                )
            }))
    }
    fn run_actions(&self, run: &Value, cx: &Context<Self>) -> Div {
        let run_id = id(run);
        let mut row = h_flex().flex_wrap().justify_end().gap_2();
        if let Some(chat) = run["conversation_id"].as_i64() {
            row = row.child(
                self.button("open-run-conversation", "↗ 查看会话", cx)
                    .text_color(Colors::get(cx).primary)
                    .on_click(
                        cx.listener(move |s, _, w, cx| s.open_conversation(chat as i32, w, cx)),
                    ),
            );
        } else if let Some(topic) = self.owner.upgrade().and_then(|s|s.read(cx).automation_topic(&run["bot_target"])) {
            let target=run["bot_target"].clone();
            row=row.child(self.button("open-run-topic","查看群聊话题",cx)
                .text_color(Colors::get(cx).primary)
                .on_click(cx.listener(move|s,_,w,cx|{
                    let _=s.owner.update(cx,|owner,cx|{
                        if owner.automation_topic(&target)==Some(topic){owner.open_bot_topic(topic,w,cx);}
                    });
                })));
        } else {
            row = row.child(div().text_xs().child(text("未生成会话")));
        }
        for (key, label) in [
            ("retry_of_run_id", "查看原运行"),
            ("retry_run_id", "查看补跑记录"),
        ] {
            if let Some(linked) = run[key].as_i64() {
                row = row
                    .child(self.button(label, label, cx).on_click(
                        cx.listener(move |s, _, _, cx| s.related_run(linked as i32, cx)),
                    ));
            }
        }
        if run["status"] == "running" {
            row = row.child(
                self.button("cancel-run", "取消运行", cx)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.perform("automation_cancel_run", json!({"runId":run_id}), cx)
                    })),
            );
        }
        if self.retryable(run) {
            row = row.child(self.button("retry-run", "补跑", cx).on_click(cx.listener(
                move |s, _, w, cx| {
                    s.confirm(
                        (
                            "automation_retry_run",
                            json!({"runId":run_id}),
                            "使用当前任务配置重新执行这条失败记录？".into(),
                        ),
                        w,
                        cx,
                    )
                },
            )));
        }
        row
    }
    fn run_record(&self, run: &Value, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let (label, color) = status(run);
        let header = h_flex()
            .flex_wrap()
            .gap_5()
            .child(div().text_color(rgb(color)).child(text(label)))
            .child(text(match s(run, "trigger") {
                "schedule" => "按计划",
                "retry" => "补跑",
                _ => "手动",
            }))
            .child(text(date(if run["started_at"].is_null() {
                &run["created_at"]
            } else {
                &run["started_at"]
            })))
            .child(text(duration(run)));
        let message = run["error"].as_str()
            .map(labels::run_error)
            .unwrap_or_else(|| s(run, "summary").to_owned());
        let notification = notification(run);
        v_flex()
            .id(("automation-run", id(run) as usize))
            .gap_3()
            .p_5()
            .border_1()
            .border_color(c.border)
            .rounded(px(10.))
            .bg(c.background)
            .text_xs()
            .child(header)
            .when(!message.is_empty(), |v| {
                v.child(
                    div()
                        .text_color(if run["error"].is_string() {
                            c.danger()
                        } else {
                            c.muted_fg
                        })
                        .child(text(message)),
                )
            })
            .when_some(notification, |v, n| v.child(text(n)))
            .when_some(run["notification_error"].as_str(), |v, e| {
                v.child(div().text_color(c.danger()).child(text(e.to_owned())))
            })
            .child(self.run_actions(run, cx))
    }
    fn timeline(&self, cx: &Context<Self>) -> Div {
        let mut records = v_flex().gap_4();
        for run in &self.runs {
            records = records.child(
                (if self.width < px(760.) {
                    v_flex()
                } else {
                    h_flex()
                })
                .items_start()
                .gap(px(22.))
                .child(
                    div()
                        .w(px(110.))
                        .flex_shrink_0()
                        .pt_4()
                        .text_xs()
                        .text_color(Colors::get(cx).muted_fg)
                        .child(text(date(&run["created_at"]))),
                )
                .child(div().flex_1().min_w_0().child(self.run_record(run, cx))),
            );
        }
        records
    }
    fn history_footer(&self, cx: &Context<Self>) -> Div {
        let end = (self.offset + self.runs.len()).min(self.total);
        h_flex()
            .mt_5()
            .gap_2()
            .child(div().flex_1().text_xs().child(text(format!(
                "第 {}–{end} 条，共 {} 条",
                if self.total == 0 { 0 } else { self.offset + 1 },
                self.total
            ))))
            .child(
                self.button("runs-previous", "← 上一页", cx)
                    .disabled(self.loading || self.offset == 0)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.offset = s.offset.saturating_sub(PAGE_SIZE);
                        s.reload(cx);
                    })),
            )
            .child(
                self.button("runs-next", "下一页 →", cx)
                    .disabled(self.loading || end >= self.total)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.offset += PAGE_SIZE;
                        s.reload(cx);
                    })),
            )
    }
    fn history_actions(&self, single: bool, cx: &Context<Self>) -> Div {
        use gpui_kit::{assets::IconName, component::Icon};
        let refresh = Colors::get(cx)
            .button("refresh-automations", "刷新", Icon::from(IconName::RotateCw).size_3p5())
            .size_8().rounded_full()
            .disabled(self.loading || self.busy)
            .styles(|styles| styles.disabled(|v| v.opacity(0.5)))
            .on_click(cx.listener(|s, _, _, cx| s.reload(cx)));
        h_flex().gap_2().flex_shrink_0().child(refresh)
            .when(!single, |v| v.child(self.retry_batch_button(cx)))
    }

    pub(super) fn history_view(&self, single: bool, cx: &Context<Self>) -> Div {
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .flex_wrap()
                    .gap(px(14.))
                    .mb_5()
                    .justify_between()
                    .child(
                        h_flex().flex_shrink_0().gap_2()
                            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(text("运行记录")))
                            .child(div().text_xs().text_color(Colors::get(cx).muted_fg)
                                .child(text(format!("{} 次执行", self.total)))),
                    )
                    .child(
                        h_flex()
                            .min_w_0()
                            .max_w_full()
                            .flex_wrap()
                            .gap_2()
                            .child(self.filters_view(cx))
                            .child(self.history_actions(single, cx)),
                    ),
            )
            .child(if single {
                self.timeline(cx).into_any_element()
            } else if self.width < px(900.) {
                self.compact_history(cx).into_any_element()
            } else {
                self.history_table(cx).into_any_element()
            })
            .when(self.runs.is_empty(), |v| {
                v.child(div().py_8().child(text(if self.loading {
                    "正在读取运行记录…"
                } else {
                    "暂无运行记录"
                })))
            })
            .child(self.history_footer(cx))
    }
    fn compact_history(&self, cx: &Context<Self>) -> Div {
        let mut list = v_flex().gap_4();
        for run in &self.runs {
            let task_id = run["automation_id"].as_i64().unwrap_or_default() as i32;
            let task = self.tasks.iter().find(|t| id(t) == task_id);
            list = list.child(
                v_flex()
                    .id(("compact-run", id(run) as usize))
                    .gap_2()
                    .child(
                        self.button(
                            "compact-task",
                            task.map(|t| s(t, "name")).unwrap_or("任务已删除"),
                            cx,
                        )
                        .justify_start()
                        .disabled(task.is_none() || self.busy)
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.change_screen(Screen::Detail(task_id), w, cx)
                        })),
                    )
                    .child(self.run_record(run, cx)),
            );
        }
        list
    }
}
