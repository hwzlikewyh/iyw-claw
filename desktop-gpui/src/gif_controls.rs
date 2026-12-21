use super::*;
use gpui_kit::base::{Slider, SliderIndicator, SliderTrack};
fn action(id: &'static str, label: &'static str, glyph: IconName) -> Button {
    Button::new(id)
        .ghost()
        .size_8()
        .rounded(px(8.))
        .tooltip(label)
        .accessibility_label(label)
        .icon(Icon::from(glyph).size_4())
}

impl Player {
    fn toolbar(&self, cx: &Context<Self>) -> Div {
        h_flex()
            .min_h_10()
            .flex_shrink_0()
            .flex_wrap()
            .gap_2()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(Colors::get(cx).border)
            .child(crate::preview_zoom::controls(
                self.zoom,
                |s: &mut Self, z| {
                    s.zoom = z;
                },
                cx,
            ))
            .child(div().border_l_1().border_color(Colors::get(cx).border).px_2().text_xs().child("GIF"))
            .child(
                action("gif-save", "保存原文件", IconName::Download)
                    .disabled(self.decoder.is_none() || self.saving)
                    .on_click(cx.listener(|s, _, _, cx| s.save(cx))),
            )
    }

    fn progress(&self, total: usize, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let progress = self.slider.read(cx).value().end() / (total - 1) as f32;
        let thumb = div()
            .absolute()
            .top(px(-4.))
            .left(relative(progress))
            .ml(px(-6.))
            .size(px(12.))
            .rounded_full()
            .bg(c.primary);
        let indicator = SliderIndicator::new(&self.slider)
            .relative()
            .h(px(4.))
            .w_full()
            .rounded_full()
            .bg(c.muted)
            .child(div().h_full().rounded_full().bg(c.primary).w(relative(progress)))
            .child(thumb);
        let track = SliderTrack::new(&self.slider).absolute().inset_0().px_2().flex().items_center().child(indicator);
        let slider = Slider::new(&self.slider)
            .track_focus(&self.focus)
            .accessibility_label("帧位置")
            .relative()
            .size_full()
            .child(track);
        div().flex_1().min_w_16().h_8().relative().child(slider)
    }

    fn controls(&self, d: &decoder::Decoder, cx: &Context<Self>) -> Div {
        let total = d.count;
        let (label, icon) = if self.playing { ("暂停", IconName::Pause) } else { ("播放", IconName::Play) };
        let current = self.frame.as_ref().map_or(0, |v| v.index + 1);
        h_flex()
            .flex_shrink_0()
            .flex_wrap()
            .justify_center()
            .gap_1()
            .p_2()
            .border_t_1()
            .border_color(Colors::get(cx).border)
            .child(
                action("gif-back", "上一帧", IconName::ChevronLeft)
                    .on_click(cx.listener(move |s, _, w, cx| s.seek(s.index + total - 1, w, cx))),
            )
            .child(action("gif-play", label, icon).on_click(cx.listener(|s, _, _, cx| {
                s.playing = !s.playing;
                s.timer = None;
                cx.notify();
            })))
            .child(
                action("gif-next", "下一帧", IconName::ChevronRight)
                    .on_click(cx.listener(|s, _, w, cx| s.seek(s.index + 1, w, cx))),
            )
            .child(self.progress(total, cx))
            .child(
                div()
                    .id("gif-counter")
                    .role(Role::Status)
                    .aria_label(format!("第 {current} 帧"))
                    .min_w(px(78.))
                    .text_right()
                    .text_xs()
                    .child(format!("{current} / {total}")),
            )
    }

    fn canvas(&self, cx: &Context<Self>) -> AnyElement {
        let c = Colors::get(cx);
        if let Some(error) = &self.error {
            return v_flex()
                .flex_1()
                .justify_center()
                .items_center()
                .gap_2()
                .p_4()
                .text_xs()
                .child(error.clone())
                .child(
                    Button::new("retry-gif")
                        .small()
                        .outline()
                        .rounded_full()
                        .label("重试")
                        .on_click(cx.listener(|s, _, w, cx| s.load(w, cx))),
                )
                .into_any_element();
        }
        let Some(frame) = &self.frame else {
            return h_flex().flex_1().justify_center().text_sm().child("正在加载…").into_any_element();
        };
        div()
            .id("gif-canvas")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_scroll()
            .bg(c.muted.opacity(0.3))
            .p_3()
            .child(
                div()
                    .m_auto()
                    .w(relative(self.zoom))
                    .h(relative(self.zoom))
                    .child(img(frame.image.clone()).size_full().object_fit(ObjectFit::Contain)),
            )
            .into_any_element()
    }
}

impl Render for Player {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.schedule(Duration::ZERO, w, cx);
        let c = Colors::get(cx);
        let mut body = v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .bg(c.background)
            .text_color(c.foreground)
            .child(self.toolbar(cx))
            .child(self.canvas(cx));
        if let Some(d) = self.decoder.as_ref().filter(|_| self.error.is_none()) {
            if d.count > 1 {
                body = body.child(self.controls(d, cx));
            }
            body = body.child(
                v_flex()
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(c.border)
                    .gap_1()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(
                        h_flex()
                            .justify_between()
                            .child(format!("{} × {}", d.width, d.height))
                            .child(format!("{} 帧", d.count)),
                    )
                    .when(d.count == 1, |v| v.child("该文件只有一帧，是静态 GIF。"))
                    .when(self.expected.is_some_and(|n| n != 0 && n != d.count), |v| {
                        v.child("返回的帧数与请求不一致。")
                    }),
            );
        }
        body.when_some(self.notice.as_ref(), |v, text| v.child(div().px_3().text_xs().child(text.clone())))
    }
}
