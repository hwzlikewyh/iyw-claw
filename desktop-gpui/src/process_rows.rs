use super::*;
use gpui_kit::base::Button;

impl ProcessSurface {
    pub(super) fn list(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut list = v_flex().w_full().min_w_0().gap_1();
        for index in range {
            let row = &mut self.rows[index];
            if row.data.text() {
                list = list.child(
                    div().w_full().pb(px(10.)).child(
                        TextView::markdown(("step-text", index), row.data.detail.clone())
                            .selectable(true),
                    ),
                );
                continue;
            }
            if row.fold.sample(cx.reduce_motion() || !window.is_visible()) {
                window.request_animation_frame();
            }
            let key = row.data.key.clone();
            let header = row_button(row, index, self.stage == Stage::Streaming, window, cx)
                .on_click(cx.listener(move |s, _, _, cx| {
                    if let Some(r) = s
                        .rows
                        .iter_mut()
                        .find(|r| r.data.key == key && r.data.expandable())
                    {
                        r.fold.toggle();
                        cx.notify();
                    }
                }));
            let mut item = v_flex().w_full().min_w_0().child(header);
            if row.data.expandable() && (row.fold.height > 0. || row.fold.open) {
                item = item.child(
                    row.fold
                        .content(("row-content", index), details(row, index, window, cx)),
                );
            }
            list = list.child(item);
        }
        list
    }
}

fn details(row: &Row, index: usize, window: &Window, cx: &App) -> Div {
    let colors = crate::appearance::Colors::get(cx);
    let narrow = f32::from(window.viewport_size().width) <= 640.;
    let body = if row.data.thinking() {
        v_flex()
            .w_full()
            .min_w_0()
            .mt(px(5.))
            .mb_1()
            .pl_3()
            .pr_1()
            .border_l(px(3.))
            .border_color(colors.border)
            .text_size(px(13.))
            .line_height(px(20.))
    } else {
        v_flex()
            .w_full()
            .min_w_0()
            .mt_1()
            .mb(px(10.))
            .px(px(14.))
            .py(px(10.))
            .rounded(px(14.))
            .bg(colors.muted)
            .text_xs()
            .line_height(relative(1.55))
    };
    let body = source_links(body, &row.data.sources.links, (narrow, colors));
    excerpt(body, row, (index, window))
}

fn source_links(
    mut body: Div,
    links: &[(String, String)],
    (narrow, colors): (bool, crate::appearance::Colors),
) -> Div {
    for (slot, (title, href)) in links.iter().enumerate() {
        let url = href.clone();
        body = body.child(
            Button::new(("source", slot))
                .accessibility_label(title.clone())
                .flex()
                .items_center()
                .justify_start()
                .gap_2()
                .text_xs()
                .py_1()
                .when(narrow, |b| b.min_h(px(44.)))
                .text_color(colors.muted_fg)
                .child(Icon::from(gpui_kit::assets::IconName::FileText).size(px(14.)))
                .child(title.clone())
                .on_click(move |_, _, cx| cx.open_url(&url)),
        );
    }
    body
}

fn excerpt(mut body: Div, row: &Row, (index, window): (usize, &Window)) -> Div {
    let narrow = f32::from(window.viewport_size().width) <= 640.;
    let text = if row.data.thinking() {
        &row.data.detail
    } else {
        &row.data.sources.excerpt
    };
    if !text.is_empty() {
        body = body.child(
            div()
                .id(("tool-excerpt", index))
                .role(Role::Region)
                .aria_label(if row.data.thinking() {
                    "深度思考内容"
                } else {
                    "网页摘要"
                })
                .max_h(px(if row.data.thinking() {
                    (if narrow { 160_f32 } else { 200_f32 })
                        .min(f32::from(window.viewport_size().height) * 0.35)
                } else {
                    220.
                }))
                .w_full()
                .overflow_y_scroll()
                .child(
                    TextView::markdown(("step-excerpt", index), text.clone())
                        .selectable(row.fold.open),
                ),
        );
    }
    body
}
