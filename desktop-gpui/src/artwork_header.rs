use super::*;

impl DesignPanel {
    fn header(&self, cx: &Context<Self>) -> Div {
        let list = matches!(self.body, Body::List(_));
        let title = if list { "任务成果".to_owned() } else { self.title() };
        let colors = Colors::get(cx);
        let (label, icon) =
            if self.expanded { ("退出全屏", IconName::Minimize2) } else { ("全屏预览", IconName::Maximize2) };
        h_flex()
            .flex_shrink_0()
            .min_h_10()
            .gap_1()
            .px_1p5()
            .py_1()
            .border_b_1()
            .border_color(colors.border)
            .when(!list, |bar| {
                bar.child(
                    button("design-return", "返回成果列表", IconName::ArrowLeft)
                        .on_click(cx.listener(|s, _, w, cx| s.back(w, cx))),
                )
            })
            .child(
                Icon::from(if list { IconName::PackageOpen } else { IconName::Layers })
                    .size_3p5()
                    .text_color(colors.muted_fg),
            )
            .child(
                div()
                    .id("design-title")
                    .flex_1()
                    .min_w_0()
                    .px_1()
                    .truncate()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .child(title.clone())
                    .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(title.clone()).build(w, cx)),
            )
            .when(!list, |bar| bar.children(self.picker(cx)))
            .child(button("design-expand", label, icon).on_click(cx.listener(|s, _, _, cx| s.expand(cx))))
            .child(
                button("design-close", if list { "关闭成果列表" } else { "关闭设计预览" }, IconName::X)
                    .on_click(cx.listener(|s, _, _, cx| s.close(cx))),
            )
    }
}
impl Render for DesignPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.body {
            Body::List(view) => view.clone().into_any_element(),
            Body::Viewer(view) => view.clone().into_any_element(),
            #[cfg(windows)]
            Body::Layers(view) => view.clone().into_any_element(),
            Body::Unavailable => div().p_3().text_sm().child("当前平台无法合成图层。").into_any_element(),
        };
        v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(self.header(cx))
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key != "escape" {
                    return;
                }
                if s.expanded {
                    s.expand(cx);
                } else {
                    s.close(cx);
                }
                w.prevent_default();
                cx.stop_propagation();
            }))
            .child(div().flex_1().min_h_0().min_w_0().child(content))
    }
}

fn button(id: &'static str, label: &'static str, icon: IconName) -> Button {
    Button::new(id)
        .ghost()
        .size_8()
        .rounded(px(8.))
        .icon(Icon::from(icon).size_4())
        .tooltip(label)
        .accessibility_label(label)
}
