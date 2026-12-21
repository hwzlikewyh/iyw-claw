use super::*;
impl Render for Settings {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::appearance::Preferences::selected(cx).apply_zoom(w);
        let c = Colors::get(cx);
        let narrow = f32::from(w.viewport_size().width) < 768.;
        if !narrow && self.drawer {
            self.toggle_drawer(w,cx);
        }
        let head = self.settings_header(narrow, cx);
        let animate = !self.web_section_active() && !cx.reduce_motion();
        let opacity = self.page_motion.sample(self.section.key, animate, w);
        let drawer = crate::page_motion::drawer(self.drawer, narrow, w, cx);
        let content = crate::page_motion::present(div().size_full().child(self.body(w, cx)), opacity);
        let main = h_flex()
            .flex_1()
            .w_full()
            .min_h_0()
            .when(!narrow, |v| v.child(self.nav(false, w, cx)))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .child(content),
            );
        let shell = v_flex()
            .relative()
            .size_full()
            .bg(c.background)
            .text_color(c.foreground)
            .overflow_hidden()
            .font(crate::dialog_controls::font())
            .on_key_down(cx.listener(|s,e:&KeyDownEvent,w,cx|{
                if s.drawer && e.keystroke.key=="escape" && !s.search.update(cx,|input,cx|input.marked_text_range(w,cx).is_some()) {
                    s.toggle_drawer(w,cx);
                    w.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .child(
                gpui_kit::component::TitleBar::new()
                    .h(px(if narrow { 44. } else { 32. }))
                    .child(head),
            )
            .child(main);
        if narrow { self.with_drawer((shell, drawer), w, cx) } else { shell }
    }
}
impl Settings {
    fn settings_header(&self, narrow: bool, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        h_flex()
            .relative()
            .h(px(if narrow { 44. } else { 32. }))
            .w_full()
            .flex_shrink_0()
            .justify_center()
            .bg(c.background.blend(c.muted.opacity(0.7)))
            .border_b_1()
            .border_color(c.border)
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_sm()
                    .child(text(crate::native_language::label("SettingsShell",&["title"]).unwrap_or("设置"))),
            )
            .when(narrow && !self.drawer, |h| {
                h.child(
                    gpui_kit::base::Button::new("settings-menu")
                        .accessibility_label("设置菜单")
                        .absolute()
                        .left(px(12.)).rounded_full()
                        .hover(move|v|v.bg(c.muted))
                        .focus_visible(move|v|v.bg(c.muted))
                        .tooltip(|w,cx|gpui_kit::component::tooltip::Tooltip::new("设置菜单").build(w,cx))
                        .size(px(32.))
                        .flex()
                        .justify_center()
                        .items_center()
                        .child(navigation::glyph("Menu", 16.))
                        .on_click(cx.listener(|s, _, w, cx| s.toggle_drawer(w,cx))),
                )
            })
    }

    fn with_drawer(&self, (shell, drawer): (Div, gpui_kit::base::motion::PresenceSample), w: &Window, cx: &Context<Self>) -> Div {
        shell
            .when(drawer.should_render(), |v| {
                v.child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(black().opacity(0.8 * drawer.progress))
                        .when(self.drawer, |backdrop| backdrop.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, _, w, cx| s.toggle_drawer(w,cx)),
                        )),
                )
                .child(
                    self.nav(true, w, cx)
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(-40. * (1. - drawer.progress)))
                        .opacity(drawer.progress)
                        .occlude(),
                )
            })
    }
}
