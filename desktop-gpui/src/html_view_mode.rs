use super::*;
use gpui_kit::{assets::IconName, base::Button, component::Icon, prelude::FluentBuilder};
use std::time::Duration;

const POSITION_TIMEOUT: Duration = Duration::from_millis(180);

impl HtmlDocument {
    pub(crate) fn observe_header<T: 'static>(view: &Entity<Self>, cx: &mut Context<T>) {
        let mut current = view.read(cx).header_state();
        cx.observe(view, move |_, view, cx| {
            let state = view.read(cx);
            if current.0 != state.title || current.1 != state.mode_status() {
                current = state.header_state();
                cx.notify();
            }
        })
        .detach();
    }

    pub(crate) fn header_state(&self) -> (Option<String>, (bool, bool, bool)) {
        (self.title.clone(), self.mode_status())
    }

    fn mode_row(c: Colors) -> Div {
        gpui_kit::component::h_flex()
            .flex_shrink_0()
            .gap(px(2.))
            .p(px(2.))
            .rounded(px(8.))
            .bg(c.muted)
    }

    pub(crate) fn mode_controls(view: &Entity<Self>, cx: &App) -> Option<Div> {
        let state = view.read(cx);
        let (available, reading, switching) = state.mode_status();
        if !available && !reading && !switching {
            return None;
        }
        let c = Colors::get(cx);
        let mut row = Self::mode_row(c);
        for (native, label, caption, icon) in [
            (false, "按原版预览", "原版", IconName::FileCode),
            (true, "原生阅读", "阅读", IconName::BookOpenText),
        ] {
            let active = reading == native;
            let target = view.downgrade();
            let button = Button::new(label)
                .accessibility_label(label)
                .selected(active)
                .aria_toggled(active.into())
                .disabled(switching)
                .occlude()
                .when(!active, |b| b.tooltip(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(label).build(w, cx)
                }))
                .h(px(24.))
                .px_2()
                .gap_1()
                .flex()
                .items_center()
                .rounded(px(6.))
                .text_xs()
                .text_color(c.muted_fg)
                .when(active, |b| {
                    b.bg(c.background).text_color(c.foreground).shadow_sm()
                })
                .when(!active, |b| {
                    b.hover(move |v| v.text_color(c.foreground).bg(c.background.opacity(0.6)))
                })
                .focus_visible(move |b| b.border_1().border_color(c.primary))
                .child(Icon::from(icon).size(px(14.)))
                .child(text(caption))
                .on_click(move |_, w, cx| {
                    let _ = target.update(cx, |s, cx| s.switch_to(native, w, cx));
                });
            row = row.child(button);
        }
        Some(row)
    }

    fn switch_to(&mut self, native: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.switching.is_some() || self.reading.is_some() == native {
            return;
        }
        if native {
            self.read_native(w, cx);
        } else {
            self.original(w, cx);
        }
    }

    pub(crate) fn mode_status(&self) -> (bool, bool, bool) {
        (
            self.can_read_native(),
            self.reading.is_some(),
            self.switching.is_some(),
        )
    }

    fn read_native(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.can_read_native() {
            return;
        }
        let Some(source) = self.source.clone() else {
            return;
        };
        let generation = self.generation;
        let position = self.read_position(cx);
        self.switching = Some(cx.spawn_in(w, async move |owner, cx| {
            let content = cx
                .background_executor()
                .spawn(async move { reader::read(&source, true) })
                .await;
            let position = position.await;
            let _ = owner.update_in(cx, |s, w, cx| {
                if s.generation != generation {
                    return;
                }
                s.switching = None;
                match content {
                    Ok(Some(html)) => s.enter_reader((html, position), w, cx),
                    _ => {
                        s.reader_unavailable = true;
                        s.notice = Some("此页面需要网页排版，已保留原版预览。");
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn read_position(&self, cx: &App) -> Task<reader::Position> {
        let (send, receive) = async_channel::bounded(1);
        if let Some(web) = &self.web {
            let _ = web.read(cx).raw().evaluate_script_with_callback(
                reader::WEB_POSITION,
                move |data| {
                    let _ = send.try_send(reader::Position::parse(&data));
                },
            );
        }
        let executor = cx.background_executor().clone();
        cx.background_executor().spawn(async move {
            receive
                .recv()
                .with_timeout(POSITION_TIMEOUT, &executor)
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default()
        })
    }

    fn enter_reader(
        &mut self,
        (mut html, position): (reader::Content, reader::Position),
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        self.drop_web(cx);
        environment::discard_idle(cx);
        self.generation += 1;
        self.prefer_reading = true;
        if html.title.is_some() {
            self.title = html.title.take();
        }
        self.error = None;
        self.resume = position.moved().then_some(position);
        self.reading = Some(html.mount(w, cx));
    }

    fn can_read_native(&self) -> bool {
        !self.prefer_reading
            && self.reading.is_none()
            && self.entry.is_some()
            && !self.reader_unavailable
            && self.switching.is_none()
            && self
                .source
                .as_ref()
                .is_some_and(|s| s.reader_available(reader::READING_LIMIT))
    }

    fn original(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(article) = &self.reading {
            self.resume.get_or_insert_with(|| article.position());
        }
        self.prefer_reading = false;
        if let Some(entry) = self.entry.clone() {
            self.release_reader(cx);
            self.mount(&entry, w, cx);
        } else {
            self.load(w, cx);
        }
    }

    pub(super) fn restore_web_position(&mut self, cx: &mut Context<Self>) {
        let script = self.resume.take().and_then(|position| position.script());
        let (Some(script), Some(web)) = (script, self.web.as_ref()) else {
            self.show_document(cx);
            return;
        };
        let generation = self.generation;
        let (send, receive) = async_channel::bounded(1);
        let result = web.read(cx).raw().evaluate_script_with_callback(&script, move |_| {
            let _ = send.try_send(());
        });
        if result.is_err() {
            self.show_document(cx);
            return;
        }
        // 避免先露出文档顶部再跳到锚点。旧运行时不回调时仍然按时显示正文。
        let executor = cx.background_executor().clone();
        self.reveal = Some(cx.spawn(async move |owner, cx| {
            let _ = receive.recv().with_timeout(POSITION_TIMEOUT, &executor).await;
            let _ = owner.update(cx, |s, cx| {
                if s.generation == generation && s.ready {
                    s.show_document(cx);
                }
            });
        }));
    }

    pub(crate) fn mode_action(view: &Entity<Self>, cx: &App) -> Option<Button> {
        let state = view.read(cx);
        let reading = state.reading.is_some();
        let switching = state.switching.is_some();
        if !reading && !switching && !state.can_read_native() {
            return None;
        }
        let (label, icon) = if reading {
            ("按原版预览", IconName::FileCode)
        } else {
            ("原生阅读", IconName::BookOpenText)
        };
        let c = Colors::get(cx);
        let target = view.downgrade();
        Some(
            c.button(label, label, Icon::from(icon).size_4())
                .size_8()
                .rounded_full()
                .flex_shrink_0()
                .occlude()
                .disabled(switching)
                .when(reading, |b| {
                    b.bg(c.primary.opacity(0.10)).text_color(c.primary_text())
                })
                .on_click(move |_, w, cx| {
                    let _ = target.update(cx, |s, cx| {
                        s.switch_to(!reading, w, cx);
                    });
                }),
        )
    }

    pub(super) fn original_action(&self, cx: &Context<Self>) -> Button {
        let c = Colors::get(cx);
        Button::new("html-original")
            .accessibility_label("按原版预览")
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .h_8()
            .px_3()
            .rounded_full()
            .border_1()
            .border_color(c.border)
            .text_color(c.foreground)
            .hover(move |v| v.bg(c.muted))
            .focus_visible(move |v| v.border_color(c.primary))
            .child(Icon::from(IconName::FileCode).size_4())
            .child(text("按原版预览"))
            .on_click(cx.listener(|s, _, w, cx| s.original(w, cx)))
    }
}
