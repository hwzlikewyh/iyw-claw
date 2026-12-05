use super::*;
use super::{points::pick, view::action_button};
use crate::dialog_controls::Metrics;
use gpui_kit::{assets::IconName, component::Icon};

impl FileDialog {
    pub(super) fn points_body(&self, w: &Window, cx: &Context<Self>) -> Div {
        if self.point.is_some() {
            return self.point_form(w, cx);
        }
        let toolbar = self.point_toolbar(cx);
        let mut list = v_flex().gap_3().pr_1();
        if self.loading {
            list = list.child(div().p_8().text_center().child(text("正在加载…")));
        } else if self.points.is_empty() {
            list = list.child(
                div()
                    .p_8()
                    .text_center()
                    .text_color(Colors::get(cx).muted_fg)
                    .child(text("暂无切片")),
            );
        }
        for (i, point) in self.points.iter().enumerate() {
            list = list.child(self.point_card((i, point), cx));
        }
        let mut body = v_flex().min_h_0().flex_1().gap_3().child(toolbar).child(
            div()
                .id("library-points")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(list),
        );
        if !self.error.is_empty() {
            body = body.child(
                h_flex().gap_2().child(self.error_view(cx)).child(
                    button("retry-library-points", "重试", cx)
                        .on_click(cx.listener(|s, _, _, cx| s.load_points(cx))),
                ),
            );
        }
        body
    }
    fn point_card(&self, (index, point): (usize, &Value), cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let header = self.point_header((index, point), cx);
        let question = pick(
            point,
            &["question", "originalQuestion", "original_question"],
        );
        v_flex()
            .p_3()
            .border_1()
            .border_color(c.border)
            .rounded(px(7.))
            .child(header)
            .child(
                div()
                    .mt_3()
                    .max_h(px(100.))
                    .overflow_hidden()
                    .line_clamp(5)
                    .text_color(c.muted_fg)
                    .child(text(pick(point, &["content", "origin_text", "md_content"]))),
            )
            .when(!question.is_empty(), |v| {
                v.child(
                    div()
                        .mt_2()
                        .text_xs()
                        .text_color(c.muted_fg)
                        .child(text(format!("问题：{question}"))),
                )
            })
    }
    fn point_icon(&self, (i, label, icon): (usize, &'static str, IconName), cx: &App) -> Button {
        let c = Colors::get(cx);
        Button::new((label, i))
            .accessibility_label(label)
            .size(px(32.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .disabled(self.busy)
            .hover(move |s| s.bg(c.muted))
            .child(Icon::from(icon).size(px(14.)))
    }
    fn point_form(&self, w: &Window, cx: &Context<Self>) -> Div {
        let fields = self.point_inputs(cx);
        let footer = Metrics(1.)
            .footer(w)
            .child(
                action_button("cancel-point-edit", "取消", 0, cx)
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.point = None;
                        s.error.clear();
                        cx.notify();
                    })),
            )
            .child(
                action_button("save-point-edit", "保存", 1, cx)
                    .disabled(!self.can_submit(cx))
                    .on_click(cx.listener(|s, _, w, cx| s.submit(w, cx))),
            );
        let mut form = v_flex()
            .min_h_0()
            .flex_1()
            .gap_3()
            .child(fields)
            .child(footer);
        if !self.error.is_empty() {
            form = form.child(self.error_view(cx));
        }
        v_flex().flex_1().min_h_0().child(
            div()
                .id("point-form-scroll")
                .min_h_0()
                .overflow_y_scroll()
                .child(form),
        )
    }
    fn point_field(&self, label: &str, input: impl IntoElement) -> Div {
        v_flex().gap_1().child(text(label.to_owned())).child(input)
    }
}

impl FileDialog {
    fn point_toolbar(&self, cx: &Context<Self>) -> Div {
        h_flex()
            .justify_between()
            .gap_2()
            .flex_shrink_0()
            .child(
                div()
                    .text_xs()
                    .text_color(Colors::get(cx).muted_fg)
                    .child(text(format!("共 {} 个切片", self.points.len()))),
            )
            .child(
                action_button("add-library-point", "＋ 新增切片", 1, cx)
                    .h(px(32.))
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, w, cx| s.edit_point(Value::Null, w, cx))),
            )
    }
    fn point_header(&self, (index, point): (usize, &Value), cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let title = pick(point, &["chunkTitle", "chunk_title"])
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let id = pick(point, &["pointId", "point_id"]);
        let edit = point.clone();
        h_flex()
            .items_start()
            .gap_2()
            .justify_between()
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .gap_1()
                    .child(div().truncate().font_weight(FontWeight::MEDIUM).child(text(
                        if title.is_empty() {
                            "未命名切片".into()
                        } else {
                            title
                        },
                    )))
                    .child(
                        div()
                            .text_xs()
                            .text_color(c.muted_fg)
                            .child(text(id.clone())),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        self.point_icon((index, "编辑切片", IconName::Pencil), cx)
                            .on_click(
                                cx.listener(move |s, _, w, cx| s.edit_point(edit.clone(), w, cx)),
                            ),
                    )
                    .child(
                        self.point_icon((index, "删除切片", IconName::Trash), cx)
                            .on_click(
                                cx.listener(move |s, _, w, cx| s.delete_point(id.clone(), w, cx)),
                            ),
                    ),
            )
    }
    fn point_inputs(&self, cx: &App) -> Div {
        let background = Colors::get(cx).muted.opacity(0.4);
        v_flex()
            .gap_3()
            .child(
                self.point_field(
                    "标题",
                    Styled::h(Input::new(&self.name), px(36.))
                        .bg(background)
                        .aria_label("标题")
                        .disabled(self.busy)
                        .h(px(36.))
                        .rounded_full(),
                ),
            )
            .child(
                self.point_field(
                    "内容",
                    Textarea::new(&self.content)
                        .bg(background)
                        .aria_label("内容")
                        .disabled(self.busy)
                        .h(px(160.))
                        .rounded(px(16.)),
                ),
            )
            .child(
                self.point_field(
                    "问题",
                    Styled::h(Input::new(&self.question), px(36.))
                        .bg(background)
                        .aria_label("问题")
                        .disabled(self.busy)
                        .h(px(36.))
                        .rounded_full(),
                ),
            )
    }
}
