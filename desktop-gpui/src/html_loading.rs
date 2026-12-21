use super::*;
use std::time::Duration;

// 外部字体、图片或脚本仍未返回时，也允许查看已经排版的正文。
const MAX_HIDDEN: Duration = Duration::from_millis(650);

impl HtmlDocument {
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
