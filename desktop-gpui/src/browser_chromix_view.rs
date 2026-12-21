use super::*;

impl Surface {
    fn page(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let rect = self.rect.clone();
        let target = self.layout.target.clone();
        let connected = self.subscription.is_some();
        let owner = cx.weak_entity();
        let image = self.frame.clone();
        let pixels = image.as_deref().map(viewport::dimensions);
        canvas(
            move |bounds, w, _| {
                if connected && target.get() != Some(viewport::viewport(bounds.size, w.scale_factor())) {
                    w.on_next_frame(move |w, cx| {
                        let _ = owner.update(cx, |s, cx| s.measure(bounds, w, cx));
                    });
                }
                let fit = pixels
                    .map(|p| viewport::fitted(bounds, p))
                    .unwrap_or(bounds);
                rect.set(fit);
                fit
            },
            move |bounds, fit, w, _| {
                if let Some(image) = image {
                    let _ = w.paint_image(bounds, fit, Corners::all(px(0.)), image, 0, false);
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }

    fn retry(&self, reason: &str, cx: &Context<Self>) -> AnyElement {
        v_flex()
            .size_full()
            .gap_2()
            .items_center()
            .justify_center()
            .text_sm()
            .child(reason.to_string())
            .child(
                Button::new("browser-frame-retry")
                    .outline()
                    .small()
                    .label("重新连接画面")
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.stop(cx);
                        s.sync(cx);
                    })),
            )
            .into_any_element()
    }
}

impl Render for Surface {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(error) = &self.error {
            return self.retry(error, cx);
        }
        let mut area = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .id("chromix-surface")
            .role(Role::Canvas)
            .aria_label("完整浏览器网页")
            .bg(cx.theme().background)
            .child(self.page(cx))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .size(px(1.))
                    .overflow_hidden()
                    .opacity(0.)
                    .child(Input::new(&self.field).aria_label("浏览器网页输入")),
            )
            .when(self.frame.is_none(), |v| {
                v.flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("正在连接完整浏览器…")
            })
            .on_mouse_move(cx.listener(Self::motion))
            .on_scroll(cx.listener(Self::wheel))
            .capture_key_down(cx.listener(Self::down))
            .capture_key_up(cx.listener(Self::up));
        for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            area = area
                .on_mouse_down(button, cx.listener(Self::press))
                .on_mouse_up(button, cx.listener(Self::release))
                .on_mouse_up_out(button, cx.listener(Self::release));
        }
        area.into_any_element()
    }
}
