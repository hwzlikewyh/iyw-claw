use super::*;

impl ToolPanel {
    fn row(&self, index: usize, cx: &Context<Self>) -> Div {
        let t = &self.items[index];
        let c = Colors::get(cx);
        let content = task_title(t, c);
        let row = h_flex()
            .gap_3()
            .w_full()
            .items_start()
            .child(
                Icon::from(IconName::Terminal)
                    .size_4()
                    .mt_1()
                    .text_color(c.muted_fg),
            )
            .child(content);
        let mut body = v_flex()
            .w_full()
            .gap_2()
            .py_3()
            .border_b_1()
            .border_color(c.border);
        let Some(target) = t.target() else {
            return body.child(row);
        };
        if self.confirm.as_ref() == Some(&target) {
            return body
                .child(row)
                .child(self.confirmation((index, target), cx));
        }
        let stop = Button::new(("stop-tool", index))
            .outline()
            .small()
            .rounded_full()
            .accessibility_label("停止任务")
            .label("停止任务")
            .disabled(self.request.is_some())
            .on_click(cx.listener(move |s, _, _, cx| {
                s.confirm = Some(target.clone());
                cx.notify();
            }));
        body = body.child(row.child(stop));
        body
    }

    fn confirmation(&self, (i, target): (usize, Target), cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        h_flex()
            .flex_wrap()
            .gap_2()
            .p_2()
            .rounded(px(8.))
            .bg(c.muted)
            .child(
                div()
                    .flex_1()
                    .min_w(rems(9.))
                    .text_xs()
                    .line_height(rems(1.15))
                    .child("停止后，关联的子进程和未保存的工作也可能关闭。"),
            )
            .child(
                Button::new(("keep-tool", i))
                    .ghost()
                    .small()
                    .rounded_full()
                    .label("取消")
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.confirm = None;
                        cx.notify();
                    })),
            )
            .child(
                Button::new(("confirm-tool", i))
                    .small()
                    .rounded_full()
                    .label("确认停止")
                    .text_color(c.danger())
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if s.confirm.as_ref() == Some(&target) {
                            s.refresh(Some(target.clone()), cx);
                        }
                    })),
            )
    }
}

impl Render for ToolPanel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.request.is_some();
        let c = Colors::get(cx);
        let label = if busy {
            "正在同步…".into()
        } else {
            format!("{} 个后台任务", self.items.len())
        };
        let refresh = Button::new("sync-tools")
            .outline()
            .small()
            .rounded_full()
            .icon(IconName::RefreshCw)
            .label("刷新")
            .accessibility_label("同步任务状态")
            .disabled(busy)
            .on_click(cx.listener(|s, _, _, cx| s.refresh(None, cx)));
        let head = h_flex()
            .justify_between()
            .gap_2()
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(label))
            .child(refresh);
        let rows = v_flex()
            .id("background-tool-rows")
            .min_h_0()
            .max_h(w.viewport_size().height * 0.55)
            .overflow_y_scroll()
            .children((0..self.items.len()).map(|i| self.row(i, cx)));
        v_flex()
            .min_w_0()
            .gap_2()
            .child(head)
            .child(
                div()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .line_height(rems(1.25))
                    .child("只停止确认不再使用的工具。长命令可能仍在运行服务或等待输入。"),
            )
            .children(
                self.error
                    .clone()
                    .map(|s| div().text_xs().text_color(c.danger()).child(s)),
            )
            .children(
                self.notice
                    .clone()
                    .map(|s| div().text_xs().text_color(c.primary_text()).child(s)),
            )
            .when(
                !busy && self.error.is_none() && self.items.is_empty(),
                |v| {
                    v.child(
                        div()
                            .py_6()
                            .text_center()
                            .text_sm()
                            .text_color(c.muted_fg)
                            .child("暂无后台任务"),
                    )
                },
            )
            .child(rows)
    }
}

fn task_title(t: &BackgroundTask, c: Colors) -> Div {
    let date =
        crate::relative_time::local_date_text(&t.updated_at, "%m-%d %H:%M").unwrap_or_default();
    let status = match t.status.as_str() {
        "running" | "active" => "执行中",
        "starting" => "启动中",
        "waiting" => "等待中",
        _ => "待同步",
    };
    let meta = format!("{} · {status}   {date}", t.kind_name());
    let label = t.title.trim();
    let label = if label.is_empty() {
        t.kind_name()
    } else {
        label
    };
    let title: String = label.chars().take(200).collect();
    v_flex()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(div().text_xs().text_color(c.muted_fg).child(meta))
        .child(
            div()
                .text_sm()
                .line_height(rems(1.25))
                .line_clamp(2)
                .child(title),
        )
}
