use super::*;
use iyw_claw_lib::update::native;

const WAIT_INTERVAL: Duration = Duration::from_secs(1);
pub(super) const IDLE_DELAY: Duration = Duration::from_secs(5 * 60);
#[cfg(windows)]
use super::install::begin;
use super::install::blocker;

impl UpdateCheck {
    pub(super) fn recover(&mut self, cx: &mut Context<Self>) {
        if self.recovering {
            return;
        }
        let Some(host) = local::current() else { return };
        self.recovering = true;
        let state = host.state.clone();
        let job = host
            .runtime
            .spawn(async move { native::recover(&state).await });
        cx.spawn(async move |owner, cx| {
            let result = job
                .await
                .map_err(|_| "任务恢复中断".to_string())
                .and_then(|v| v);
            let _ = owner.update(cx, |s, cx| {
                s.recovering = false;
                s.recovery_error = result.err().map(|e| crate::request_error::sanitize(&e));
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn safety(&self, intent: Intent, cx: &App) -> Option<&'static str> {
        let Some(owner) = self.owner.as_ref().and_then(WeakEntity::upgrade) else {
            return Some("updateErrors.tasksActive");
        };
        let w = owner.read(cx);
        if self.recovering || self.recovery_error.is_some() {
            return Some("updateTasks.recoveryPending");
        }
        if !w.draft.read(cx).content().text().is_empty()
            || !w.attachments.is_empty()
            || w.drafts.values().any(|v| !v.text().is_empty())
            || w.tabs
                .draft
                .as_ref()
                .is_some_and(|draft| !draft.input.text().is_empty())
            || w.bots
                .inputs
                .values()
                .any(|input| !input.read(cx).content().text().is_empty())
            || w.delivery.drafts().any(|input| !input.text().is_empty())
            || w.followup_blocked()
            || w.queue_blocks_update()
            || cx.windows().len() > 1
        {
            return Some("unsaved");
        }
        if intent == Intent::Silent
            && (w.visible && cx.active_window().is_some()
                || w.dialog_count > 0
                || w.page_view.is_some()
                || w.browser.is_some()
                || w.auxiliary_open
                || w.conversation_share.is_some()
                || !self
                    .inactive_since
                    .is_some_and(|at| at.elapsed() >= IDLE_DELAY))
        {
            return Some("unsaved");
        }
        if intent != Intent::Force {
            if w.cards.waiting() || w.bots.cards.values().any(|cards| cards.waiting()) {
                return Some("updateTasks.interactionPending");
            }
            if w.busy || w.streaming {
                return Some("updateTasks.agentActive");
            }
        }
        None
    }

    pub(super) fn cancel_wait(&mut self, cx: &mut Context<Self>) {
        self.waiting = None;
        self.error = None;
        self.transition(Phase::Ready, cx);
    }

    pub(super) fn wait_for_tasks(&mut self, cx: &mut Context<Self>) {
        self.transition(Phase::Waiting, cx);
        self.waiting = Some(cx.spawn(async move |owner, cx| loop {
            let task = cx
                .background_executor()
                .spawn(async { blocker(Duration::ZERO) });
            let result = task.await;
            let next = owner.update(cx, |s, cx| {
                if s.status != Phase::Waiting {
                    return false;
                }
                let reason = match result {
                    Ok(reason) => reason.or_else(|| s.safety(Intent::WhenIdle, cx)),
                    Err(_) => {
                        s.failed(message("updateErrors.tasksActive"), cx);
                        return false;
                    }
                };
                if let Some(key) = reason {
                    let description = blocked(key);
                    if s.error.as_deref() != Some(description) {
                        s.error = Some(description.to_owned());
                        cx.notify();
                    }
                    return true;
                }
                s.begin_install(Intent::WhenIdle, cx);
                false
            });
            if !next.unwrap_or(false) {
                break;
            }
            cx.background_executor().timer(WAIT_INTERVAL).await;
        }));
    }

    pub(super) fn install(&mut self, intent: Intent, cx: &mut Context<Self>) {
        if self.checking() || self.recovering {
            return;
        }
        if !self.is_prepared() {
            return self.prepare(Some(intent), cx);
        }
        if intent == Intent::WhenIdle && self.supports_handoff() {
            self.wait_for_tasks(cx);
            return;
        }
        self.waiting = None;
        self.begin_install(intent, cx);
    }

    #[cfg(not(windows))]
    fn begin_install(&mut self, _: Intent, cx: &mut Context<Self>) {
        release::view_release(cx);
    }

    #[cfg(windows)]
    fn begin_install(&mut self, intent: Intent, cx: &mut Context<Self>) {
        let Some(prepared) = self.prepared.clone() else {
            return;
        };
        if let Some(reason) = self.safety(intent, cx) {
            self.deferred(intent, reason, cx);
            return;
        }
        self.error = None;
        self.transition(Phase::Installing, cx);
        let percent = self.progress.visible as u32;
        let action = cx
            .background_executor()
            .spawn(async move { begin(prepared, intent, percent) });
        cx.spawn(async move |owner, cx| {
            let result = action.await;
            let _ = owner.update(cx, |s, cx| match result {
                Ok(Some(handoff)) => s.finalize(handoff, intent, cx),
                Ok(None) => s.transition(Phase::Launched, cx),
                Err(error) => s.install_failed(intent, &error, cx),
            });
        })
        .detach();
    }

    fn deferred(&mut self, intent: Intent, reason: &str, cx: &mut Context<Self>) {
        if intent == Intent::Silent {
            self.transition(Phase::Ready, cx);
            self.schedule_silent(cx);
        } else if intent == Intent::WhenIdle {
            self.wait_for_tasks(cx);
        } else {
            self.failed(blocked(reason), cx);
        }
    }

    #[cfg(windows)]
    fn install_failed(&mut self, intent: Intent, error: &str, cx: &mut Context<Self>) {
        if error == "update_blocked:disabled" && intent == Intent::Silent {
            self.silent_wait = None;
            self.transition(Phase::Ready, cx);
        } else if error == download::OFFER_CHANGED {
            self.offer_changed(intent != Intent::Silent, cx);
        } else if let Some(reason) = error.strip_prefix("update_blocked:") {
            self.deferred(intent, reason, cx);
        } else {
            eprintln!("更新向导准备失败，已保留当前工作台");
            self.failed(message("updateErrors.installFailed"), cx);
        }
    }

    #[cfg(windows)]
    fn finalize(
        &mut self,
        handoff: iyw_claw_lib::update::native_package::Handoff,
        intent: Intent,
        cx: &mut Context<Self>,
    ) {
        if let Some(reason) = self.safety(intent, cx) {
            self.deferred(intent, reason, cx);
            return;
        }
        let (Some(host), Some(release)) = (local::current(), self.release.clone()) else {
            self.failed(message("updateErrors.installFailed"), cx);
            return;
        };
        let state = host.state.clone();
        if intent == Intent::Force {
            self.transition(Phase::Preparing, cx);
        }
        let claim = host.runtime.spawn(async move {
            native::claim_restart(
                &state,
                &release,
                (intent == Intent::Force, intent == Intent::Silent),
            )
            .await
        });
        cx.spawn(async move |owner, cx| {
            let result = claim
                .await
                .map_err(|_| "更新调用已中断".to_owned())
                .and_then(|r| r);
            let _ = owner.update(cx, |s, cx| match result {
                Ok(guard) if s.safety(intent, cx).is_none() => {
                    s.restart = Some(guard);
                    handoff.accept();
                    cx.quit();
                }
                Ok(guard) => {
                    drop(guard);
                    if intent == Intent::Force {
                        s.recover(cx);
                    }
                    s.deferred(intent, "unsaved", cx);
                }
                Err(error) => s.install_failed(intent, &error, cx),
            });
        })
        .detach();
    }
}

pub(super) fn blocked(key: &str) -> &'static str {
    match key {
        "agent_operation_active" => message("updateTasks.agentActive"),
        "automation_active" => message("updateTasks.automationActive"),
        "terminal_open" => message("updateTasks.terminalOpen"),
        "voice_active" => message("updateTasks.voiceActive"),
        "interaction_pending" => message("updateTasks.interactionPending"),
        "unrecoverable_task" => message("updateTasks.unrecoverable"),
        "pause_timeout" => message("updateTasks.pauseTimeout"),
        "recovery_pending" => message("updateTasks.recoveryPending"),
        "unsaved" if crate::native_language::english() => {
            "Save your drafts and close other windows before updating."
        }
        "unsaved" => "请先保存草稿并关闭其他窗口，再继续更新。",
        key if !message(key).is_empty() => message(key),
        _ => message("updateErrors.tasksActive"),
    }
}
