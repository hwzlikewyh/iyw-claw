use super::*;

impl Browser {
    #[cfg(not(windows))]
    pub(super) fn restore_site_data(
        &mut self,
        (id, view): (String, Entity<WebView>),
        url: String,
        cx: &mut Context<Self>,
    ) {
        // WKWebView 和 WebKitGTK 由各自的持久上下文恢复站点数据。
        if self.site_data.take().is_some() {
            self.tool_notice("切换浏览器内核后，请在网页中重新登录。", false, cx);
        }
        if view.read(cx).raw().load_url(&url).is_err() {
            self.loading.remove(&id);
            self.error = Some("网页加载失败".into());
        }
    }

    #[cfg(windows)]
    pub(super) fn restore_site_data(
        &mut self,
        (id, view): (String, Entity<WebView>),
        url: String,
        cx: &mut Context<Self>,
    ) {
        let Some(data) = self.site_data.take() else {
            if view.read(cx).raw().load_url(&url).is_err() {
                self.loading.remove(&id);
                self.error = Some("网页加载失败".into());
            }
            return;
        };
        self.pending.insert(
            id.clone(),
            page::PendingPage {
                url,
                _building: None,
            },
        );
        // 只在当前工作台的空白 WebView 中导入，页面脚本不会收到数据。
        let (tx, rx) = async_channel::bounded(1);
        let result = view.read(cx).raw().call_devtools_protocol(
            "Storage.setCookies",
            &data.to_string(),
            move |result| {
                let _ = tx.try_send(result.is_some());
            },
        );
        if result.is_err() {
            self.finish_restore(id, false, cx);
            return;
        }
        cx.spawn(async move |owner, cx| {
            let ok = rx.recv().await.unwrap_or(false);
            let _ = owner.update(cx, |b, cx| b.finish_restore(id, ok, cx));
        })
        .detach();
    }

    #[cfg(windows)]
    fn finish_restore(&mut self, id: String, success: bool, cx: &mut Context<Self>) {
        let Some(url) = self.pending.remove(&id).map(|pending| pending.url) else {
            return;
        };
        let Some(page) = self.pages.get(&id) else {
            return;
        };
        if !success {
            eprintln!("登录状态未完全迁移，继续打开网页");
        }
        if page.read(cx).raw().load_url(&url).is_err() {
            self.loading.remove(&id);
            self.error = Some("网页加载失败".into());
        }
        cx.notify();
    }
}
