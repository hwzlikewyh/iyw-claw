use super::*;
use gpui_kit::base::ElementExt;
use std::time::Duration;

// 外部字体、图片或脚本仍未返回时，也允许查看已经排版的正文。
const MAX_HIDDEN: Duration = Duration::from_millis(650);

impl HtmlDocument {
    pub(super) fn watch_lifetime(w: &mut Window, cx: &mut Context<Self>) {
        cx.observe_window_visibility(w, |s, state, _, cx| {
            s.window_visible = state.is_visible();
            if !s.window_visible {
                environment::discard_idle(cx);
                Source::forget_recent(cx);
            }
            s.sync_visibility(cx);
        })
        .detach();
        cx.on_release(|s: &mut Self, cx| {
            s.release_reader(cx);
            if let Some(source) = s.source.take().filter(|_| s.window_visible) {
                source.retain_briefly(cx);
            }
            if let Some(key) = s.recycle.take() {
                if let (true, Some(web)) = (s.ready && s.window_visible, s.web.take()) {
                    environment::park(key, web, cx);
                }
                environment::release(cx);
            }
        })
        .detach();
    }

    pub(super) fn shown(&self) -> bool {
        self.visible && self.window_visible
    }

    pub(crate) fn show(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        self.sync_visibility(cx);
    }

    fn sync_visibility(&mut self, cx: &mut Context<Self>) {
        let visible = self.shown();
        if !visible {
            self.hide_pictures(cx);
        }
        if let Some(view) = &self.web {
            let show = visible && !self.awaiting_layout && self.reveal.is_none();
            view.update(cx, |web, _| {
                if show {
                    web.show()
                } else {
                    web.hide()
                }
                crate::web_mount::memory_target(web, visible);
            });
        }
        cx.notify();
    }

    // 图表或脚本可能在首次执行时只测一次视口，等实际容器完成布局再导航。
    pub(super) fn loading(&self, cx: &Context<Self>) -> Div {
        let view = crate::native_text_preview::loading("正在加载 HTML 文档", cx);
        if !self.awaiting_layout || !self.shown() {
            return view;
        }
        let owner = cx.weak_entity();
        let generation = self.generation;
        view.relative().on_prepaint(move |bounds, w, cx| {
            if bounds.is_empty() {
                return;
            }
            w.defer(cx, move |_, cx| {
                let _ = owner.update(cx, |s, cx| {
                    if s.generation == generation && s.awaiting_layout && s.shown() {
                        s.navigate(bounds, cx);
                    }
                });
            });
        })
    }

    fn navigate(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        let (Some(web), Some(key)) = (&self.web, &self.recycle) else {
            return;
        };
        self.awaiting_layout = false;
        let view = web.read(cx);
        let result = crate::web_mount::set_viewport(view, bounds)
            .and_then(|_| view.raw().load_url(&key.url));
        match result {
            Ok(()) => self.wait_for_first_paint(cx),
            Err(error) => self.failed(format!("网页预览加载失败：{error}"), cx),
        }
    }

    pub(super) fn wait_for_first_paint(&mut self, cx: &mut Context<Self>) {
        let generation = self.generation;
        self.reveal = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(MAX_HIDDEN).await;
            let _ = view.update(cx, |s, cx| {
                if s.generation == generation && !s.ready {
                    s.show_document(cx);
                }
            });
        }));
    }
}
