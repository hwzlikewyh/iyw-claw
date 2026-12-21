use super::*;
use crate::session_details::{format, Details};
impl Usage {
    pub(super) fn sessions_view(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut body = v_flex()
            .gap_3()
            .border_t_1()
            .border_color(c.border)
            .pt_5()
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label(&["conversations", "title"])),
                    )
                    .when(!self.loading && self.session_error.is_none(), |v| {
                        v.child(
                            form::status(
                                &label(&["conversations", "count"])
                                    .replace("{count}", &self.sessions.len().to_string()),
                                false,
                                cx,
                            )
                            .text_xs()
                            .line_height(rems(1.)),
                        )
                    }),
            );
        if self.loading || self.page_loading {
            body = body.child(
                form::status("加载对话用量…", false, cx)
                    .text_xs()
                    .line_height(rems(1.)),
            );
        } else if let Some(error) = &self.session_error {
            body = body.child(
                form::status(error, true, cx)
                    .text_xs()
                    .line_height(rems(1.)),
            );
        } else if self.sessions.is_empty() {
            body = body.child(
                form::status(&label(&["conversations", "empty"]), false, cx)
                    .text_xs()
                    .line_height(rems(1.)),
            );
        } else {
            let mut table = v_flex().child(self.table_header(cx));
            for (i, row) in self.session_rows.iter().enumerate() {
                table = table.child(self.session_row((i, row), cx));
            }
            body = body.child(table);
        }
        let pages = self.sessions.len().div_ceil(PAGE_SIZE);
        if pages > 1 {
            body = body.child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .text_xs()
                    .line_height(rems(1.))
                    .text_color(c.muted_fg)
                    .child(
                        label(&["conversations", "page"])
                            .replace("{page}", &(self.page + 1).to_string())
                            .replace("{pages}", &pages.to_string()),
                    )
                    .child(
                        Button::new("usage-previous")
                            .ghost()
                            .size_8()
                            .rounded(px(26.))
                            .icon(IconName::ChevronLeft)
                            .accessibility_label("上一页")
                            .tooltip("上一页")
                            .disabled(self.page == 0 || self.page_loading)
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.page -= 1;
                                s.load_page(cx);
                            })),
                    )
                    .child(
                        Button::new("usage-next")
                            .ghost()
                            .size_8()
                            .rounded(px(26.))
                            .icon(IconName::ChevronRight)
                            .accessibility_label("下一页")
                            .tooltip("下一页")
                            .disabled(self.page + 1 >= pages || self.page_loading)
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.page += 1;
                                s.load_page(cx);
                            })),
                    ),
            );
        }
        body
    }
    fn table_header(&self, cx: &App) -> Div {
        let c = Colors::get(cx);
        h_flex()
            .border_b_1()
            .border_color(c.border)
            .text_xs()
            .line_height(rems(1.))
            .text_color(c.muted_fg)
            .child(
                div()
                    .w(relative(0.4))
                    .py_2()
                    .pr_3()
                    .child(label(&["conversations", "conversation"])),
            )
            .when(self.content_width >= 672., |v| {
                v.child(
                    div()
                        .flex_1()
                        .px_2()
                        .py_2()
                        .child(label(&["conversations", "model"])),
                )
            })
            .children(["tokens", "points"].map(|key| {
                div()
                    .flex_1()
                    .px_2()
                    .py_2()
                    .text_right()
                    .child(label(&["conversations", key]))
            }))
            .when(self.content_width >= 512., |v| {
                v.child(
                    div()
                        .flex_1()
                        .pl_2()
                        .py_2()
                        .text_right()
                        .child(label(&["conversations", "updatedAt"])),
                )
            })
    }
    fn session_row(
        &self,
        (index, (summary, stats, error)): (usize, &(Value, Option<Value>, Option<String>)),
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let c = Colors::get(cx);
        let title = summary["title"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("未命名会话")
            .to_owned();
        let (api, summary_copy, stats_copy) = (
            self.api.clone(),
            summary.clone(),
            stats.clone().unwrap_or_default(),
        );
        let title_button = gpui_kit::base::Button::new(("usage-session", index))
            .accessibility_label(title.clone())
            .tooltip({
                let hint = title.clone();
                move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx)
            })
            .focus_visible(move |v| v.bg(c.muted).text_color(c.primary_text()))
            .w_full()
            .flex()
            .justify_start()
            .rounded(px(4.))
            .text_xs()
            .line_height(rems(1.))
            .font_weight(FontWeight::MEDIUM)
            .hover(move |s| s.text_color(c.primary))
            .child(div().truncate().child(title))
            .on_click(move |_, w, cx| {
                Details::open_settings(
                    api.clone(),
                    (summary_copy.clone(), stats_copy.clone()),
                    w,
                    cx,
                );
            });
        let total = stats.as_ref().and_then(format::total);
        let tokens = total.map(format::tokens).unwrap_or_else(|| "--".into());
        h_flex()
            .id(("usage-session-line", index))
            .border_b_1()
            .border_color(c.border.opacity(0.6))
            .hover(move |s| s.bg(c.muted.opacity(0.25)))
            .text_xs()
            .line_height(rems(1.))
            .child(
                v_flex()
                    .min_w_0()
                    .w(relative(0.4))
                    .py_3()
                    .pr_3()
                    .child(title_button)
                    .when(error.is_some(), |v| {
                        v.child(
                            form::status(&label(&["conversations", "loadFailed"]), true, cx)
                                .text_xs()
                                .line_height(rems(1.)),
                        )
                    }),
            )
            .when(self.content_width >= 672., |v| {
                v.child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .px_2()
                        .py_3()
                        .truncate()
                        .text_color(c.muted_fg)
                        .child(summary["model"].as_str().unwrap_or("--").to_owned()),
                )
            })
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .px_2()
                    .py_3()
                    .text_right()
                    .child(tokens),
            )
            .child(
                div().min_w_0().flex_1().px_2().py_3().text_right().child(
                    stats
                        .as_ref()
                        .map(|s| format::points(s, false))
                        .unwrap_or_else(|| "统计中".into()),
                ),
            )
            .when(self.content_width >= 512., |v| {
                v.child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .pl_2()
                        .py_3()
                        .text_right()
                        .text_color(c.muted_fg)
                        .child(
                            summary["updated_at"]
                                .as_str()
                                .and_then(|iso| crate::relative_time::local_date_text(iso, "%m/%d"))
                                .unwrap_or_default(),
                        ),
                )
            })
    }
}
