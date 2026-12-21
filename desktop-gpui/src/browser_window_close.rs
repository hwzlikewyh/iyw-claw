use super::*;
use std::time::Duration;

const RETRY_GAP: Duration = Duration::from_millis(150);
const MAX_STEPS: usize = 40;

impl Browser {
    pub(super) fn close_detached(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.host.busy() || self.host.returning {
            return false;
        }
        if self.state.tabs.is_empty() || self.disconnected {
            return true;
        }
        if self.prompt.is_some() || self.choosing.is_some() {
            self.tool_notice("请先处理当前网页的对话框。", true, cx);
            return false;
        }
        self.tools.dismiss(cx);
        self.host.returning = true;
        self.host.restore_active = self.state.active.clone();
        self.return_next(w, cx);
        false
    }

    // 收回所有页签时，等上一个页签完成接收，且下一页已有画面再继续。
    pub(super) fn return_next(&self, w: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(w, async move |owner, cx| {
            let mut requested = None;
            for _ in 0..MAX_STEPS {
                cx.background_executor().timer(RETRY_GAP).await;
                let done = owner
                    .update_in(cx, |s, w, cx| {
                        if !s.host.returning || s.state.tabs.is_empty() {
                            return true;
                        }
                        let first = &s.state.tabs[0].id;
                        if s.state.active.as_ref() != Some(first) {
                            if requested.as_ref() != Some(first) {
                                requested = Some(first.clone());
                                s.send(json!({"action":"activate","tab":first}));
                            }
                            return false;
                        }
                        if !s.ready_to_return(cx) {
                            return false;
                        }
                        s.toggle_window(w, cx);
                        true
                    })
                    .unwrap_or(true);
                if done {
                    return;
                }
            }
            let _ = owner.update_in(cx, |s, _, cx| {
                s.host.returning = false;
                s.tool_notice("请等待网页就绪后再收回，页面已保留。", true, cx);
            });
        })
        .detach();
    }

    fn ready_to_return(&self, cx: &App) -> bool {
        if !self.can_move() {
            return false;
        }
        if self.current().is_some_and(|tab| tab.url == "about:blank") {
            return true;
        }
        if !self.state.full {
            return true;
        }
        self.surface
            .as_ref()
            .is_some_and(|s| s.read(cx).handoff_frame().is_some())
    }
}
