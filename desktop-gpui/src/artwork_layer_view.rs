use super::*;

pub(super) fn action(id: impl Into<ElementId>, name: impl Into<SharedString>, icon: IconName) -> Button {
    let label = name.into();
    Button::new(id)
        .ghost()
        .size_8()
        .rounded_full()
        .accessibility_label(label.clone())
        .tooltip(label)
        .icon(Icon::from(icon).size_3p5())
}

impl Stack {
    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let size = self.saved.as_ref().map(|s| s.size).or_else(|| self.layers.iter().find_map(|l| l.size));
        h_flex()
            .flex_wrap()
            .min_h_10()
            .px_2()
            .gap_2()
            .flex_shrink_0()
            .border_b_1()
            .border_color(Colors::get(cx).border)
            .child(crate::preview_zoom::controls(
                self.zoom,
                |s: &mut Self, z| {
                    s.viewport.reset();
                    s.zoom = z;
                },
                cx,
            ))
            .when(self.saved.is_some(), |v| {
                v.child(
                    div()
                        .border_l_1()
                        .border_color(Colors::get(cx).border)
                        .px_2()
                        .text_xs()
                        .text_color(Colors::get(cx).muted_fg)
                        .child("PSD"),
                )
            })
            .when_some(size, |v, (width, height)| {
                v.child(
                    div().pl_2().text_xs().text_color(Colors::get(cx).muted_fg).child(format!("{width} × {height}")),
                )
            })
    }

    fn composite(&self) -> (Vec<Arc<RenderImage>>, usize) {
        if let Some(saved) = self.saved.as_ref().filter(|_| !self.changed()) {
            return (vec![saved.pixels.clone()], self.layers.iter().filter(|l| !l.hidden).count());
        }
        let images: Vec<_> =
            self.order().into_iter().filter(|i| self.shown(*i)).filter_map(|i| self.layers[i].pixels.clone()).collect();
        let count = images.len();
        (images, count)
    }

    fn canvas(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let (images, shown) = self.composite();
        let caption = self.solo.map_or("合成效果", |i| &self.layers[i].name);
        v_flex()
            .min_w_0()
            .flex_1()
            .min_h_0()
            .text_xs()
            .child(
                h_flex()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .child(div().flex_1().truncate().child(caption.to_owned()))
                    .when(!self.layers.is_empty(), |v| {
                        v.child(div().text_color(c.muted_fg).child(format!("已显示 {shown} / {}", self.layers.len())))
                    }),
            )
            .child(self.stage(images, cx))
            .children(self.feedback(cx))
    }

    fn feedback(&self, cx: &Context<Self>) -> Option<Div> {
        let failed = self.layers.iter().any(|l| l.failed);
        let text = if self.saved.is_some() && self.layers.is_empty() {
            "此 PSD 仅显示文件中保存的合成图。"
        } else if self.saved.is_some() && self.changed() {
            "当前为图层重绘预览，恢复后显示原始合成图。"
        } else if self.mismatch() {
            "画布尺寸不一致。请单独查看各层，避免错位。"
        } else if failed {
            "部分图层加载失败，已保留可见内容。"
        } else if self.partial {
            "只取得部分图层，合成效果可能不完整。"
        } else if self.uncertain {
            "按返回顺序从底层向上叠放，可反转顺序。"
        } else {
            return None;
        };
        Some(
            h_flex().px_3().py_2().gap_2().text_color(Colors::get(cx).muted_fg).child(div().flex_1().child(text)).when(
                failed,
                |v| {
                    v.child(
                        Button::new("reload-stack")
                            .outline()
                            .small()
                            .label("重试")
                            .disabled(self.loading.is_some())
                            .on_click(cx.listener(|s, _, _, cx| s.load(cx))),
                    )
                },
            ),
        )
    }

    fn layer_caption(&self, (i, shown): (usize, bool), cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let layer = &self.layers[i];
        let title = layer.name.clone();
        let opacity = (f32::from(layer.opacity) * 100. / f32::from(u8::MAX)).round() as u8;
        let edge = if self.layers.len() < 2 {
            None
        } else if i == 0 {
            Some(if self.reverse { "顶层" } else { "底层" })
        } else if i + 1 == self.layers.len() {
            Some(if self.reverse { "底层" } else { "顶层" })
        } else {
            None
        };
        let caption =
            v_flex().flex_1().min_w_0().child(div().truncate().child(title.clone())).when(opacity < 100, |v| {
                v.child(
                    div().truncate().text_size(px(10.)).text_color(c.muted_fg).child(format!("不透明度 {opacity}%")),
                )
            });
        gpui_kit::base::Button::new(("layer-name", i))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_1p5()
            .text_xs()
            .rounded(px(4.))
            .accessibility_label(title.clone())
            .text_color(if shown { c.foreground } else { c.muted_fg })
            .when_some(layer.pixels.as_ref(), |v, p| {
                v.child(
                    div()
                        .size_8()
                        .rounded(px(4.))
                        .overflow_hidden()
                        .border_1()
                        .border_color(c.border)
                        .bg(c.muted)
                        .flex_shrink_0()
                        .child(img(p.clone()).size_full().object_fit(ObjectFit::Contain)),
                )
            })
            .child(caption)
            .when_some(edge, |v, label| {
                v.child(
                    div()
                        .flex_shrink_0()
                        .rounded(px(4.))
                        .bg(c.muted)
                        .px_1()
                        .py_0p5()
                        .text_size(px(10.))
                        .text_color(c.muted_fg)
                        .child(label),
                )
            })
            .disabled(layer.failed)
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(title.clone()).build(w, cx))
            .on_click(cx.listener(move |s, _, _, cx| s.toggle(i, cx)))
    }
    pub(super) fn layer_row(&self, i: usize, cx: &Context<Self>) -> Div {
        let layer = &self.layers[i];
        let c = Colors::get(cx);
        let shown = self.shown(i);
        let solo = self.solo == Some(i);
        let hint = if solo { "返回合成效果".to_owned() } else { format!("单独查看 {}", layer.name) };
        let title = layer.name.clone();
        h_flex()
            .min_h_10()
            .flex_shrink_0()
            .gap_1()
            .rounded(px(6.))
            .px_1()
            .when(solo, |v| v.bg(c.muted))
            .hover(move |v| v.bg(c.muted.opacity(0.7)))
            .child(
                action(("layer-visible", i), title.clone(), if shown { IconName::Eye } else { IconName::EyeOff })
                    .size_6()
                    .rounded(px(4.))
                    .disabled(layer.failed)
                    .on_click(cx.listener(move |s, _, _, cx| s.toggle(i, cx))),
            )
            .child(self.layer_caption((i, shown), cx))
            .when(!self.mismatch(), |v| {
                v.child(action(("layer-solo", i), hint, IconName::ScanEye).size_8().disabled(layer.failed).on_click(
                    cx.listener(move |s, _, _, cx| {
                        s.solo = (!solo).then_some(i);
                        cx.notify();
                    }),
                ))
            })
    }
}

impl Render for Stack {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.viewport.prepare(cx);
        let owner = cx.weak_entity();
        let wide = self.wide;
        let body = if wide { h_flex().items_stretch() } else { v_flex() };
        v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(self.toolbar(cx))
            .child(
                body.flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(self.canvas(cx))
                    .when(!self.layers.is_empty(), |v| v.child(self.panel(cx))),
            )
            .child(self.exports(cx))
            .on_children_prepainted(move |children, w, cx| {
                let Some(bounds) = children.get(1) else { return };
                let next = bounds.size.width >= w.rem_size() * 32.;
                if next == wide {
                    return;
                }
                let owner = owner.clone();
                w.defer(cx, move |_, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        s.wide = next;
                        cx.notify();
                    });
                });
            })
    }
}
