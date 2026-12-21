use super::*;
use std::time::Duration;

const SYNC_DELAY: Duration = Duration::from_secs(3);
const BROWSER_TASK: &str = "browser-full-engine";

impl General {
    pub(super) fn check_pending_engine(&mut self, cx: &mut Context<Self>) {
        if !self.engine.state.as_ref().is_some_and(|s| s.pending) || self.engine.error.is_some() {
            return;
        }
        self.engine.pending_check = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(SYNC_DELAY).await;
            let _ = view.update(cx, |page, cx| page.check_engine(cx));
        }));
    }

    pub(super) fn progress_label(&self, cx: &App) -> String {
        let hint = label("browserEngineInstalling", "正在安装…");
        let Some(feed) = self.engine.progress.as_ref() else {
            return hint.into();
        };
        let value = &feed.read(cx).value;
        if value["taskId"] == BROWSER_TASK {
            if let Some(percent) = value["percent"].as_u64() {
                return format!("{hint} {}%", percent.min(100));
            }
        }
        hint.into()
    }

    pub(super) fn install_browser(&mut self, cx: &mut Context<Self>) {
        if self.engine.progress.is_some()
            || self.engine.busy.is_some()
            || self.engine.state.is_none()
        {
            return;
        }
        let progress = cx.new(|_| Feed::default());
        self.engine.watch = Some(cx.observe(&progress, |_, _, cx| cx.notify()));
        self.engine.progress = Some(progress.clone());
        self.engine.error = None;
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            Feed::connect_progress(&progress, &api, "app://bootstrap-init".into(), cx).await;
            let result = cx
                .background_executor()
                .spawn(
                    async move { api.call::<Settings>("browser_install_full_engine", json!({})) },
                )
                .await;
            let _ = progress.update(cx, |feed, cx| feed.stop(cx));
            let _ = view.update(cx, |page, cx| {
                page.engine.watch = None;
                page.engine.progress = None;
                match result {
                    Err(error) => page.engine.error = Some(error),
                    Ok(_) if page.engine.busy.is_some() => page.engine.refresh_after_save = true,
                    Ok(_) => page.check_engine(cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn change_visibility(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.engine.visibility_saving {
            return;
        }
        self.engine.visibility_saving = true;
        let api = self.api.clone();
        let owner = self.owner.clone();
        let supported = self.engine.can_switch();
        cx.spawn(async move |page, cx| {
            let service = api.clone();
            let saved = cx
                .background_executor()
                .spawn(async move {
                    if !supported {
                        return Ok(());
                    }
                    save_visibility(&service, visible)
                })
                .await;
            let result = match saved {
                Ok(()) => owner
                    .update(cx, |ws, cx| ws.set_browser_visibility(visible, cx))
                    .map_err(|_| "工作台已关闭".to_string())
                    .and_then(|r| r),
                Err(error) => return finish_visibility(&page, Err(error), cx),
            };
            if result.is_err() && supported {
                let _ = cx
                    .background_executor()
                    .spawn(async move { save_visibility(&api, !visible) })
                    .await;
            }
            finish_visibility(&page, result, cx);
        })
        .detach();
        cx.notify();
    }
}

fn save_visibility(api: &Service, visible: bool) -> Result<(), String> {
    let reply = api.call::<Value>("browser_set_visibility", json!({"enabled":visible}))?;
    if reply["visible"] == visible {
        Ok(())
    } else {
        Err("浏览器可见性保存后不一致，请重试。".into())
    }
}

fn finish_visibility(page: &WeakEntity<General>, result: Result<(), String>, cx: &mut AsyncApp) {
    let _ = page.update(cx, |s, cx| {
        s.engine.visibility_saving = false;
        if let Err(error) = result {
            s.engine.error = Some(error);
        } else {
            s.check_engine(cx);
        }
        cx.notify();
    });
}
