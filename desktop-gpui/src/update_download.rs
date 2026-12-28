use super::*;
#[cfg(windows)]
use iyw_claw_lib::update::native_package;
#[cfg(windows)]
pub(super) type Installer = native_package::Prepared;

#[cfg(windows)]
pub(super) use iyw_claw_lib::update::native::OFFER_CHANGED;
#[cfg(windows)]
const DOWNLOAD_LIMIT: Duration = Duration::from_secs(21 * 60);

pub(crate) fn managed_install() -> bool {
    #[cfg(windows)]
    {
        static MANAGED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        return local::current().is_some()
            && *MANAGED.get_or_init(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|path| iyw_claw_lib::desktop_bootstrap::resolve_install_root(&path))
                    .is_some_and(|root| {
                        root.join("app/iyw-claw.exe").is_file()
                            && root.join("app/start-workspace.ps1").is_file()
                    })
            });
    }
    #[cfg(not(windows))]
    false
}

impl UpdateCheck {
    pub(super) fn managed_install(&self) -> bool {
        managed_install()
    }

    pub(super) fn can_download(&self) -> bool {
        local::current().is_some()
            && self
                .release
                .as_deref()
                .and_then(Release::installer)
                .is_some()
    }

    pub(super) fn is_prepared(&self) -> bool {
        #[cfg(windows)]
        return self.prepared.is_some();
        #[cfg(not(windows))]
        false
    }

    pub(super) fn supports_handoff(&self) -> bool {
        #[cfg(windows)]
        return self
            .prepared
            .as_ref()
            .is_some_and(|value| value.automatic());
        #[cfg(not(windows))]
        false
    }

    #[cfg(windows)]
    pub(super) fn prepare(&mut self, intent: Option<Intent>, cx: &mut Context<Self>) {
        if self.checking() || self.status == Phase::Waiting {
            return;
        }
        let Some(release) = self.release.clone() else {
            return;
        };
        if !self.can_download() {
            return;
        }
        let (tx, rx) = async_channel::bounded::<u32>(1);
        self.progress = Default::default();
        self.error = None;
        self.transition(Phase::Downloading, cx);
        let latest = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let pending = latest.clone();
        let job = cx.background_executor().spawn(async move {
            download(release, intent.is_none(), move |percent| {
                if pending.swap(percent, std::sync::atomic::Ordering::Relaxed) != percent {
                    let _ = tx.try_send(percent);
                }
            })
        });
        cx.spawn(async move |owner, cx| {
            while rx.recv().await.is_ok() {
                let percent = latest.load(std::sync::atomic::Ordering::Relaxed);
                if owner
                    .update(cx, |s, cx| {
                        s.progress.downloaded = percent;
                        if percent >= 100 {
                            s.transition(Phase::Verifying, cx);
                        } else if s.modal.is_some() {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
            let result = job.await;
            let _ = owner.update(cx, |s, cx| s.finished_download(result, intent, cx));
        })
        .detach();
    }

    #[cfg(not(windows))]
    pub(super) fn prepare(&mut self, _: Option<Intent>, cx: &mut Context<Self>) {
        release::view_release(cx);
    }

    pub(super) fn clear_offer(&mut self) {
        #[cfg(windows)]
        {
            self.prepared = None;
        }
        self.release = None;
        self.cached_notes = None;
        self.notified = None;
        self.error = None;
        self.silent_wait = None;
        self.required_timer = None;
        self.enforced = false;
    }

    #[cfg(windows)]
    pub(super) fn offer_changed(&mut self, manual: bool, cx: &mut Context<Self>) {
        self.clear_offer();
        self.history = Default::default();
        self.transition(Phase::Idle, cx);
        if manual && self.modal.is_some() {
            self.query(CheckReason::Manual, cx);
        }
    }

    #[cfg(windows)]
    fn finished_download(
        &mut self,
        result: Result<Option<Installer>, String>,
        intent: Option<Intent>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(Some(installer)) => self.prepared = Some(Arc::new(installer)),
            Ok(None) => return self.transition(Phase::Available, cx),
            Err(error) if error == OFFER_CHANGED => {
                self.offer_changed(intent.is_some() || self.modal.is_some(), cx);
                return;
            }
            Err(_) => {
                eprintln!("更新文件下载或校验未完成");
                self.failed(message("updateErrors.downloadFailed"), cx);
                return;
            }
        }
        self.transition(Phase::Ready, cx);
        if let Some(intent) = intent {
            self.install(intent, cx);
        } else {
            self.schedule_silent(cx);
            self.notify_offer(cx);
        }
    }
}

#[cfg(windows)]
fn download(
    release: Arc<Release>,
    prefetch: bool,
    send: impl Fn(u32) + Send + 'static,
) -> Result<Option<Installer>, String> {
    let host = local::current().ok_or("未连接本机服务")?;
    let state = host.state.clone();
    let cache = release::directory()?;
    local::invoke(&host, ("perform_app_update", DOWNLOAD_LIMIT), async move {
        let settings = iyw_claw_lib::update::native::settings(&state).await?;
        if prefetch && !settings.auto_download {
            return Ok(None);
        }
        let next = iyw_claw_lib::update::native::lookup(&settings, CheckReason::Manual).await?;
        let current = next
            .filter(|next| next.same_release(&release))
            .ok_or(OFFER_CHANGED)?;
        native_package::prepare(&state, (current, cache), move |n, total| {
            if total != 0 {
                send(((n * 100 / total).min(100)) as u32);
            }
        })
        .await.map(Some)
    })
}
