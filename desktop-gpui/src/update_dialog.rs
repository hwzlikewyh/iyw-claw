use crate::{
    motion::DialogLayout,
    native_dialog::NativeDialog,
    service::{local, Service},
    workspace::Workspace,
};
use gpui_kit::*;
use iyw_claw_lib::update::{native::Release, preferences::UpdatePreferences, release::CheckReason};
use std::{
    cell::Cell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

#[path = "update_download.rs"]
mod download;
pub(crate) use download::managed_install;
#[path = "update_actions.rs"]
mod actions;
#[path = "update_install.rs"]
mod install;
#[path = "update_release_notes.rs"]
mod notes;
#[path = "update_progress.rs"]
mod progress;
#[path = "update_recent_notes.rs"]
mod recent;
#[path = "update_release.rs"]
pub(crate) mod release;
#[path = "update_required.rs"]
mod required;
#[path = "update_schedule.rs"]
mod schedule;
#[path = "update_tasks.rs"]
mod tasks;
#[path = "update_dialog_view.rs"]
mod view;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Checking,
    Available,
    Downloading,
    Verifying,
    Ready,
    Waiting,
    Preparing,
    Installing,
    Launched,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Intent {
    Manual,
    WhenIdle,
    Force,
    Silent,
}

#[derive(Default)]
pub(crate) struct UpdateCheck {
    api: Option<Service>,
    owner: Option<WeakEntity<Workspace>>,
    modal: Option<WeakEntity<NativeDialog>>,
    scale: Rc<Cell<f32>>,
    status: Phase,
    release: Option<Arc<Release>>,
    preferences: Option<UpdatePreferences>,
    history: notes::History,
    cached_notes: Option<recent::CachedNotes>,
    error: Option<String>,
    recovery_error: Option<String>,
    recovering: bool,
    show_recovery: bool,
    window: Option<AnyWindowHandle>,
    notified: Option<(String, bool)>,
    last_attempt: Option<Instant>,
    generation: u64,
    required_timer: Option<Task<()>>,
    enforced: bool,
    failures: u32,
    silent_wait: Option<Task<()>>,
    waiting: Option<Task<()>>,
    automatic: Option<Task<()>>,
    inactive_since: Option<Instant>,
    progress: progress::Progress,
    #[cfg(windows)]
    prepared: Option<Arc<download::Installer>>,
    #[cfg(windows)]
    restart: Option<iyw_claw_lib::update::native::RestartGuard>,
}

pub(crate) fn message(key: &str) -> &'static str {
    let mut text = &crate::native_language::active_catalog()["SystemSettings"];
    for part in key.split('.') {
        text = &text[part];
    }
    text.as_str().unwrap_or_default()
}

impl UpdateCheck {
    pub(crate) fn available(&self) -> Option<&str> {
        self.release.as_ref().map(|r| r.version.as_str())
    }
    pub(crate) fn checking(&self) -> bool {
        matches!(
            self.status,
            Phase::Checking
                | Phase::Downloading
                | Phase::Verifying
                | Phase::Preparing
                | Phase::Installing
        )
    }
    fn progress_visible(&self) -> bool {
        matches!(
            self.status,
            Phase::Downloading | Phase::Verifying | Phase::Installing
        )
    }
    fn transition(&mut self, phase: Phase, cx: &mut Context<Self>) {
        self.status = phase;
        if let Some(modal) = &self.modal {
            let layout = self.layout();
            let _ = modal.update(cx, |s, cx| s.set_layout(layout, cx));
        }
        cx.notify();
    }

    fn query(&mut self, reason: CheckReason, cx: &mut Context<Self>) {
        if self.checking() || self.status == Phase::Waiting {
            return;
        }
        self.generation += 1;
        let generation = self.generation;
        let manual = reason == CheckReason::Manual;
        self.automatic = None;
        self.last_attempt = Some(Instant::now());
        if manual {
            self.cached_notes = None;
            self.error = None;
            self.transition(Phase::Checking, cx);
        }
        let prefs = cx
            .background_executor()
            .spawn(async move { release::query_preferences(reason) });
        cx.spawn(async move |view, cx| {
            let result = prefs.await;
            let _ = view.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                match result {
                    Ok(prefs) => s.check_channel(prefs, reason, cx),
                    Err(_) if manual => {
                        s.schedule_next(cx);
                        s.clear_offer();
                        s.failed(message("updateErrors.unknown"), cx);
                        if s.modal.is_some() {
                            s.load_notes(cx);
                        }
                    }
                    Err(_) => s.schedule_next(cx),
                }
            });
        })
        .detach();
    }

    fn check_channel(
        &mut self,
        (prefs, skip): (UpdatePreferences, bool),
        reason: CheckReason,
        cx: &mut Context<Self>,
    ) {
        self.failures = prefs.failure_count;
        self.preferences = Some(prefs.clone());
        if reason == CheckReason::Automatic {
            if skip || self.checking() || self.status == Phase::Waiting {
                self.schedule_next(cx);
                return;
            }
            self.transition(Phase::Checking, cx);
        } else if self.modal.is_some() {
            self.load_notes(cx);
        }
        let task = cx
            .background_executor()
            .spawn(async move { release::check(prefs, reason) });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |s, cx| s.checked(result, reason, cx));
        })
        .detach();
    }

    fn checked(
        &mut self,
        result: Result<Option<Release>, String>,
        reason: CheckReason,
        cx: &mut Context<Self>,
    ) {
        self.failures = if result.is_err() {
            self.failures.saturating_add(1)
        } else {
            0
        };
        self.schedule_next(cx);
        let value = match result {
            Ok(value) => value,
            Err(_) => {
                if reason == CheckReason::Automatic && self.release.is_some() {
                    let status = if self.is_prepared() {
                        Phase::Ready
                    } else {
                        Phase::Available
                    };
                    self.transition(status, cx);
                    self.schedule_silent(cx);
                    return;
                }
                self.clear_offer();
                self.refresh_fallback(cx);
                self.failed(message("updateErrors.sourceUnavailable"), cx);
                return;
            }
        };
        self.release = value.map(Arc::new);
        self.error = None;
        if self.release.is_none() {
            self.notified = None;
        }
        self.refresh_fallback(cx);
        self.arm_required(cx);
        #[cfg(windows)]
        if !self
            .prepared
            .as_ref()
            .zip(self.release.as_ref())
            .is_some_and(|(old, current)| old.matches(current))
        {
            self.prepared = None;
        }
        let status = match self.release.as_ref() {
            None => Phase::Idle,
            Some(_) if self.is_prepared() => Phase::Ready,
            Some(_) => Phase::Available,
        };
        self.transition(status, cx);
        let prefetch = self.preferences.as_ref().is_some_and(|p| p.auto_download);
        if status == Phase::Available && prefetch && self.can_download() && self.managed_install() {
            self.prepare(None, cx);
        } else if status == Phase::Ready {
            self.schedule_silent(cx);
        }
        if reason == CheckReason::Automatic && status != Phase::Idle {
            self.notify_offer(cx);
        }
    }

    fn failed(&mut self, error: impl Into<String>, cx: &mut Context<Self>) {
        self.error = Some(error.into());
        self.transition(Phase::Failed, cx);
    }

    fn opened(&mut self, modal: Entity<NativeDialog>, cx: &mut Context<Self>) {
        self.scale = modal.read(cx).scale.clone();
        self.modal = Some(modal.downgrade());
        let id = modal.entity_id();
        let view = cx.weak_entity();
        modal.update(cx, |_, cx| {
            cx.on_release(move |_, cx| {
                let _ = view.update(cx, |s, _| {
                    if s.modal.as_ref().is_some_and(|v| v.entity_id() == id) {
                        s.modal = None;
                        s.history = Default::default();
                    }
                });
            })
            .detach();
        });
        if matches!(self.status, Phase::Idle | Phase::Failed) {
            self.query(CheckReason::Manual, cx);
        } else if !self.enforced {
            self.load_notes(cx);
        }
    }
}

#[path = "update_workspace.rs"]
mod workspace_view;
