use super::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{assets::IconName, base::Button, component::Icon};
impl Pdf {
    fn button(
        &self,
        key: &'static str,
        label: &'static str,
        icon: IconName,
        cx: &Context<Self>,
    ) -> Button {
        let c = Colors::get(cx);
        Button::new(key)
            .accessibility_label(label)
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .text_color(c.muted_fg)
            .hover(move |v| v.bg(c.muted))
            .styles(|s| s.disabled(|v| v.opacity(0.4)))
            .child(Icon::from(icon).size(px(16.)))
    }
    fn zoom_controls(&self, cx: &Context<Self>) -> Div {
        h_flex()
            .gap_1()
            .child(
                self.button("pdf-zoom-out", "缩小", IconName::Minus, cx)
                    .disabled(self.zoom <= 0.5)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.rescale((s.width, s.zoom - 0.25), cx);
                    })),
            )
            .child(
                div()
                    .w(px(48.))
                    .text_center()
                    .text_xs()
                    .child(text(format!("{:.0}%", self.zoom * 100.))),
            )
            .child(
                self.button("pdf-zoom-in", "放大", IconName::Plus, cx)
                    .disabled(self.zoom >= 3.)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.rescale((s.width, s.zoom + 0.25), cx);
                    })),
            )
            .child(
                self.button("pdf-reset", "重置缩放", IconName::RotateCcw, cx)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.rescale((s.width, 1.), cx);
                    })),
            )
    }

    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        h_flex()
            .min_h(px(40.))
            .py_1()
            .px_2()
            .flex_shrink_0()
            .gap_2()
            .border_b_1()
            .border_color(c.border)
            .flex_wrap()
            .child(self.zoom_controls(cx))
            .child(
                h_flex()
                    .gap_1()
                    .pl_2()
                    .border_l_1()
                    .border_color(c.border)
                    .child(
                        self.button("pdf-previous", "上一页", IconName::ChevronLeft, cx)
                            .disabled(self.loading || self.page == 0)
                            .on_click(
                                cx.listener(|s, _, w, cx| s.load(s.page.saturating_sub(1), w, cx)),
                            ),
                    )
                    .child(
                        div().w(px(56.)).child(Styled::h(
                            Input::new(&self.page_input)
                                .aria_label("PDF 页码")
                                .disabled(self.loading)
                                .bordered(false)
                                .text_center()
                                .text_xs(),
                            px(28.),
                        )),
                    )
                    .child(div().text_xs().child(text(format!("/ {}", self.pages))))
                    .child(
                        self.button("pdf-next", "下一页", IconName::ChevronRight, cx)
                            .disabled(self.loading || self.page + 1 >= self.pages)
                            .on_click(cx.listener(|s, _, w, cx| s.load(s.page + 1, w, cx))),
                    ),
            )
    }

    pub(super) fn status_view(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut message = v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .p_5()
            .gap_3()
            .text_sm()
            .text_color(c.muted_fg)
            .child(text(if self.loading {
                "正在加载 PDF 页面…".into()
            } else {
                self.error.clone().unwrap_or_else(|| "选择 PDF 页面".into())
            }));
        if self.error.is_some() {
            message = message
                .when(
                    self.error.as_deref() == Some(render::PASSWORD_REQUIRED),
                    |message| {
                        message.child(
                            div().w(px(220.)).child(
                                Input::new(&self.password)
                                    .aria_label("PDF 密码")
                                    .content_type(
                                        gpui_kit::component::input::InputContentType::Password,
                                    ),
                            ),
                        )
                    },
                )
                .child(
                    Button::new("retry-pdf")
                        .accessibility_label("重新加载 PDF")
                        .child(text("重新加载"))
                        .on_click(cx.listener(|s, _, w, cx| s.load(s.page, w, cx))),
                );
        }
        message
    }
}

impl Render for Pdf {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let measure = canvas(
            move |bounds, w, cx| {
                let owner = owner.clone();
                w.defer(cx, move |_, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        let width = f32::from(bounds.size.width);
                        if (s.width - width).abs() > 0.5 {
                            s.rescale((width, s.zoom), cx);
                        }
                    });
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        v_flex()
            .relative()
            .size_full()
            .min_h_0()
            .child(measure)
            .child(self.toolbar(cx))
            .child(div().flex_1().min_h_0().child(self.content(cx)))
    }
}
