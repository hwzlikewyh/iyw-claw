use super::*;
use gpui_kit::component::{notification::Notification, WindowExt};

const SILENT_POLL: Duration = Duration::from_secs(15);
const START_MIN: u64 = 30;
const START_RANGE: u64 = 61;

impl UpdateCheck {
    pub(super) fn start(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.window = Some(w.window_handle());
        if local::current().is_none() {
            return;
        }
        self.recover(cx);
        self.inactive_since = (!w.is_window_active()).then(Instant::now);
        cx.observe_window_activation(w, |s, w, cx| {
            s.inactive_since = (!w.is_window_active()).then(Instant::now);
            if w.is_window_active() {
                s.silent_wait = None;
                if s.managed_install()
                    && s.failures == 0
                    && s.preferences.as_ref().is_some_and(|p| p.auto_check)
                    && s.last_attempt
                        .is_some_and(|at| at.elapsed() >= release::AUTOMATIC_INTERVAL)
                {
                    s.query(CheckReason::Automatic, cx);
                }
            } else {
                s.schedule_silent(cx);
            }
        })
        .detach();
        if self.managed_install() {
            self.refresh_brand(cx);
            let delay = START_MIN + (uuid::Uuid::new_v4().as_u128() as u64) % START_RANGE;
            self.schedule(Duration::from_secs(delay), cx);
        }
    }

    fn refresh_brand(&self, cx: &mut Context<Self>) {
        let Some(host) = local::current() else { return };
        let Some(owner) = self.owner.clone() else {
            return;
        };
        let refresh = host.runtime.spawn(iyw_claw_lib::brand::policy::refresh());
        cx.spawn(async move |_, cx| match refresh.await {
            Ok(Ok(Some(_))) => {
                let _ = owner.update(cx, |_, cx| cx.notify());
            }
            Ok(Ok(None)) => {}
            _ => eprintln!("品牌配置同步失败，已保留本地配置"),
        })
        .detach();
    }

    pub(super) fn schedule_next(&mut self, cx: &mut Context<Self>) {
        if !self.managed_install() {
            return;
        }
        let delay = match self.failures {
            0 | 2 => release::AUTOMATIC_INTERVAL,
            1 => Duration::from_secs(5 * 60),
            3 => Duration::from_secs(60 * 60),
            _ => Duration::from_secs(6 * 60 * 60),
        };
        let spread = delay.as_secs() / 5;
        let jitter = (uuid::Uuid::new_v4().as_u128() as u64) % (2 * spread + 1);
        let mut delay = Duration::from_secs(delay.as_secs() - spread + jitter);
        if self.failures == 0 {
            if let Some(reminder) = self
                .preferences
                .as_ref()
                .and_then(UpdatePreferences::reminder_delay)
            {
                const REMINDER_SPREAD_SECS: u64 = 31;
                let offset = Duration::from_secs(jitter % REMINDER_SPREAD_SECS);
                delay = delay.min(reminder.saturating_add(offset));
            }
        }
        self.schedule(delay, cx);
    }

    fn schedule(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.automatic = Some(cx.spawn(async move |panel, cx| {
            cx.background_executor().timer(delay).await;
            let _ = panel.update(cx, |s, cx| {
                if s.checking() || s.status == Phase::Waiting {
                    s.schedule_next(cx);
                } else {
                    s.query(CheckReason::Automatic, cx);
                }
            });
        }));
    }

    pub(super) fn notify_offer(&mut self, cx: &mut Context<Self>) {
        let Some(version) = self.available().map(str::to_owned) else {
            return;
        };
        let Some(window) = self.window else { return };
        let Some(owner) = self.owner.clone() else {
            return;
        };
        let ready = self.status == Phase::Ready;
        if matches!(self.status, Phase::Downloading | Phase::Verifying) {
            return;
        }
        if self.modal.is_some()
            || !iyw_claw_lib::brand::policy::visible("updates")
            || (self
                .preferences
                .as_ref()
                .is_some_and(|p| p.silent_auto_update)
                && self.supports_handoff())
        {
            return;
        }
        let identity = (version.clone(), ready);
        if self.notified.as_ref() == Some(&identity) {
            return;
        }
        self.notified = Some(identity);
        let label = message("foundUpdate").replace("{version}", &version);
        let notice = if ready && self.supports_handoff() {
            Notification::success(message("updateDownloadedHint"))
        } else if ready {
            Notification::success(self.ready_message())
        } else {
            Notification::info(label)
        };
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, w, cx| {
                w.push_notification(
                    notice.on_click(move |_, w, cx| {
                        let _ = owner.update(cx, |s, cx| s.check_update_dialog(w, cx));
                    }),
                    cx,
                );
            });
        });
    }

    pub(super) fn schedule_silent(&mut self, cx: &mut Context<Self>) {
        if !self.supports_handoff()
            || self.status != Phase::Ready
            || self.silent_wait.is_some()
            || !self
                .preferences
                .as_ref()
                .is_some_and(|p| p.auto_check && p.auto_download && p.silent_auto_update)
        {
            return;
        }
        let Some(since) = self.inactive_since else {
            return;
        };
        let delay = tasks::IDLE_DELAY
            .saturating_sub(since.elapsed())
            .max(SILENT_POLL);
        self.silent_wait = Some(cx.spawn(async move |panel, cx| {
            cx.background_executor().timer(delay).await;
            let _ = panel.update(cx, |s, cx| {
                s.silent_wait = None;
                if s.status != Phase::Ready || s.inactive_since.is_none() {
                    return;
                }
                if s.safety(Intent::Silent, cx).is_some() {
                    s.schedule_silent(cx);
                } else {
                    s.install(Intent::Silent, cx);
                }
            });
        }));
    }

    pub(crate) fn sync_preferences(&mut self, prefs: UpdatePreferences, cx: &mut Context<Self>) {
        self.preferences = Some(prefs);
        self.silent_wait = None;
        self.schedule_silent(cx);
        cx.notify();
    }
}
