use super::*;

impl Browser {
    pub(super) fn poll_downloads(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.download_polling {
            return;
        }
        self.download_polling = true;
        let owner = cx.weak_entity();
        let downloads = self.downloads.clone();
        cx.spawn_in(w, async move |_, cx| loop {
            cx.background_executor()
                .timer(DOWNLOAD_REFRESH_INTERVAL)
                .await;
            let (items, changed, active) = downloads.refresh();
            let keep_polling = owner
                .update_in(cx, |browser, _, cx| {
                    browser.download_items = items;
                    browser.download_polling = active;
                    if changed || !active {
                        cx.notify();
                    }
                    active
                })
                .unwrap_or(false);
            if !keep_polling {
                break;
            }
        })
        .detach();
    }

    pub(crate) fn cancel_download(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(remote) = self.downloads.remote_id(id) {
            self.send(json!({"action":"cancel_download","id":remote}));
            return;
        }
        self.downloads.cancel(id);
        self.download_items = self.downloads.items();
        cx.notify();
    }

    pub(crate) fn open_download(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(path) = self.downloads.completed_path(id) {
            cx.open_with_system(&path);
        } else {
            self.error = Some("下载文件已不存在，请重新下载。".into());
        }
        cx.notify();
    }

    pub(crate) fn reveal_download(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(path) = self.downloads.completed_path(id) {
            cx.reveal_path(&path);
        } else {
            self.error = Some("下载文件已不存在，请重新下载。".into());
        }
        cx.notify();
    }
}
