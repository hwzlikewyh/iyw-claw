use super::*;

const HEIGHT: f32 = 635.;
const VERTICAL_MARGIN: f32 = 96.;

impl Render for Cases {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = w.viewport_size();
        let padding = if size.width <= px(740.) { 24. } else { 30. };
        let height = (size.height - px(VERTICAL_MARGIN)).min(px(HEIGHT)).max(px(1.));
        let c = Colors::get(cx);
        let mut body = v_flex()
            .relative()
            .w_full()
            .min_h_0()
            .h(height)
            .p(px(padding))
            .font(crate::dialog_controls::font())
            .text_color(c.foreground);
        if let Some(index) = self.selected {
            body = body
                .child(self.header(index, cx))
                .when_some(self.notice.as_ref(), |s, msg| {
                    s.child(
                        div()
                            .id("case-model-warning")
                            .role(Role::Alert)
                            .text_sm()
                            .text_color(c.danger())
                            .py_1()
                            .child(msg.clone()),
                    )
                })
                .child(self.content(w, cx))
                .child(self.make_button(cx));
        } else {
            body = body.child(self.list(w, cx));
        }
        body.child(
            Button::new("close-scenario-cases")
                .accessibility_label("关闭案例")
                .absolute()
                .top(px(padding - 11.))
                .right(px(padding - 5.))
                .size(px(30.))
                .rounded_md()
                .cursor_pointer()
                .text_color(c.muted_fg)
                .hover(move |s| s.bg(c.muted).text_color(c.foreground))
                .focus_visible(move |s| s.shadow(covers::focus(c)))
                .child(icon(include_bytes!("../../public/scenario-cases/close.svg"), 15.))
                .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))),
        )
    }
}

impl Cases {
    fn back_button(&self, cx: &Context<Self>) -> Button {
        let c = Colors::get(cx);
        Button::new("scenario-cases-back")
            .track_focus(&self.back_focus)
            .accessibility_label("返回案例列表")
            .flex_shrink_0()
            .h(px(32.))
            .px_2()
            .gap_1()
            .rounded_md()
            .cursor_pointer()
            .text_xs()
            .text_color(covers::accent(c))
            .hover(move |s| s.bg(c.muted))
            .focus_visible(move |s| s.shadow(covers::focus(c)))
            .child(Icon::from(IconName::ArrowLeft).size(px(12.)))
            .child("返回案例列表")
            .on_click(cx.listener(|s, _, w, cx| s.back(w, cx)))
    }

    fn header(&self, index: usize, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let item = self.detail.as_ref().map_or(&self.items[index].0, |d| &d.case);
        let title = div()
            .flex_1()
            .min_w_0()
            .text_size(px(20.))
            .font_weight(FontWeight::MEDIUM)
            .line_height(px(28.))
            .whitespace_normal()
            .child(item.title.clone());
        v_flex()
            .flex_shrink_0()
            .min_w_0()
            .pr(px(30.))
            .pb(px(13.))
            .child(h_flex().items_start().gap_4().child(title).child(self.back_button(cx)))
            .when(!item.summary.is_empty(), |v| {
                v.child(
                    div()
                        .id("case-summary")
                        .mt(px(14.))
                        .max_h(px(80.))
                        .overflow_y_scroll()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(c.muted_fg)
                        .child(item.summary.clone()),
                )
            })
            .when(!item.tag.is_empty(), |v| {
                v.child(
                    h_flex().mt(px(if item.summary.is_empty() { 4. } else { 9. })).child(
                        div()
                            .px(px(10.))
                            .py(px(3.))
                            .rounded(px(8.))
                            .bg(c.muted.opacity(0.62))
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .child(item.tag.clone()),
                    ),
                )
            })
    }

    fn content(&self, w: &Window, cx: &Context<Self>) -> Div {
        if let Some(detail) = &self.detail {
            return self.results(detail, w, cx);
        }
        let c = Colors::get(cx);
        let state = v_flex()
            .flex_1()
            .min_h_0()
            .gap_4()
            .items_center()
            .justify_center()
            .text_size(px(14.))
            .text_color(c.muted_fg);
        if self.failed {
            return state.child("案例详情暂时无法读取，请重试。").child(
                Button::new("case-retry")
                    .accessibility_label("重新加载")
                    .cursor_pointer()
                    .h_8()
                    .rounded_full()
                    .px_3()
                    .bg(c.foreground)
                    .text_color(c.background)
                    .hover(|s| s.opacity(0.88))
                    .focus_visible(move |s| s.shadow(covers::focus(c)))
                    .child("重新加载")
                    .on_click(cx.listener(|s, _, w, cx| {
                        w.focus(&s.back_focus, cx);
                        s.reload(w, cx);
                    })),
            );
        }
        state
            .when(crate::control_motion::decorative_motion(w, cx), |v| {
                v.child(crate::running_badge::spinner(px(20.), c.muted_fg, Duration::from_secs(1)))
            })
            .child(div().id("case-loading").role(Role::Status).child("正在加载案例…"))
    }

    fn make_button(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let disabled = self.detail.is_none();
        h_flex().absolute().bottom(px(-45.)).left_0().w_full().pl(px(20.)).justify_center().child(
            Button::new("case-make-same")
                .accessibility_label("一键做同款")
                .occlude()
                .disabled(disabled)
                .h(px(28.))
                .px(px(12.))
                .gap(px(6.))
                .rounded_full()
                .bg(rgb(0x111827))
                .text_color(white())
                .text_size(px(13.))
                .font_weight(FontWeight::BOLD)
                .shadow(vec![BoxShadow::new(px(4.), px(4.), black().opacity(0.14)).blur_radius(px(2.15))])
                .when(disabled, |s| s.opacity(0.5))
                .when(!disabled, |s| s.cursor_pointer().hover(|s| s.bg(rgb(0x25334c))))
                .focus_visible(move |s| s.shadow(covers::focus(c)))
                .child(icon(include_bytes!("../../public/scenario-cases/copy.svg"), 14.))
                .child("一键做同款")
                .on_click(cx.listener(|s, _, w, cx| s.make_same(w, cx))),
        )
    }
}
