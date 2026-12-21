use super::view::action;
use super::*;
impl Stack {
    fn panel_heading(&self, cx: &Context<Self>) -> Div {
        let changed = self.changed();
        h_flex()
            .min_h_10()
            .gap_1()
            .px_1()
            .flex_shrink_0()
            .child(
                gpui_kit::base::Button::new("layer-panel")
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .flex_1()
                    .min_w_0()
                    .h_8()
                    .rounded(px(6.))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .hover({
                        let muted = Colors::get(cx).muted;
                        move |v| v.bg(muted)
                    })
                    .child(Icon::from(IconName::Layers).size_4().flex_shrink_0())
                    .accessibility_label("图层")
                    .tooltip(|w, cx| gpui_kit::component::tooltip::Tooltip::new("图层").build(w, cx))
                    .when(self.open || !self.wide, |b| {
                        b.child(div().min_w_0().flex_1().truncate().child(format!("图层 · {}", self.layers.len())))
                            .child(
                                Icon::from(if self.open { IconName::ChevronDown } else { IconName::ChevronRight })
                                    .size_3p5()
                                    .flex_shrink_0(),
                            )
                    })
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.open = !s.open;
                        cx.notify();
                    })),
            )
            .when(self.open, |v| {
                v.when(self.saved.is_none(), |v| {
                    v.child(
                        action("layer-reverse", "反转叠放顺序", IconName::ArrowDownUp)
                            .disabled(self.mismatch() || self.layers.len() < 2)
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.reverse = !s.reverse;
                                cx.notify();
                            })),
                    )
                })
                .child(
                    action("layer-reset", "恢复原始图层显隐", IconName::RotateCcw)
                        .disabled(!changed)
                        .on_click(cx.listener(|s, _, _, cx| s.reset(cx))),
                )
            })
    }

    pub(super) fn panel(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        v_flex()
            .min_h_0()
            .flex_shrink_0()
            .border_color(c.border)
            .when(self.wide, |v| v.border_l_1().h_full().w(rems(if self.open { 14. } else { 2.5 })))
            .when(!self.wide, |v| v.border_t_1().max_h(relative(0.46)))
            .child(self.panel_heading(cx))
            .when(self.open, |v| {
                v.child(
                    v_flex()
                        .id("layer-list")
                        .min_h_0()
                        .overflow_y_scroll()
                        .p_1()
                        .border_t_1()
                        .border_color(c.border)
                        .children(self.order().into_iter().rev().map(|i| self.layer_row(i, cx))),
                )
            })
    }

    pub(super) fn exports(&self, cx: &Context<Self>) -> Div {
        let ready = self.saved.is_none()
            && self.layers.len() > 1
            && !self.mismatch()
            && self.layers.iter().all(|l| l.size.is_some());
        let mut footer = v_flex().flex_shrink_0().text_xs().text_color(Colors::get(cx).muted_fg);
        if ready {
            let buttons = [("psd", "导出 PSD"), ("svg", "导出分层 SVG")].map(|(ext, label)| {
                Button::new(ext)
                    .small()
                    .outline()
                    .rounded_full()
                    .h_8()
                    .label(label)
                    .disabled(self.export.is_some())
                    .on_click(cx.listener(move |s, _, _, cx| s.save(ext, cx)))
            });
            footer = footer.child(
                h_flex().flex_wrap().gap_2().p_2().border_t_1().border_color(Colors::get(cx).border).children(buttons),
            );
        }
        footer.when_some(self.notice.as_ref(), |v, text| v.child(div().px_3().pb_2().child(text.clone())))
    }
}
