use super::*;
use std::path::PathBuf;

pub(super) struct PendingPage {
    pub(super) url: String,
    // 跟随标签的生命周期。在创建完成前关闭标签可立即取消等待。
    pub(super) _building: Option<Task<()>>,
}

fn address(input: &str) -> String {
    let s = input.trim();
    if s.is_empty() || s == "about:blank" {
        return "about:blank".into();
    }
    if url::Url::parse(s).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host()) {
        return s.to_owned();
    }
    let candidate = format!("http://{s}");
    if let Ok(url) = url::Url::parse(&candidate) {
        let host = url.host_str().unwrap_or("");
        if matches!(host, "localhost" | "127.0.0.1" | "[::1]") {
            return candidate;
        }
        if host.contains('.') && !s.chars().any(char::is_whitespace) && !s.contains("://") {
            return format!("https://{s}");
        }
    }
    let mut search = url::Url::parse("https://www.google.com/search").expect("search URL");
    search.query_pairs_mut().append_pair("q", s);
    search.into()
}
pub(super) fn allowed(url: &str) -> bool {
    url == "about:blank"
        || url::Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
}

impl Browser {
    pub(super) fn navigate(&mut self, input: String, w: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.state.active.clone() else {
            if self.initialized && self.link_url.is_none() {
                self.request_tab();
            }
            self.link_url = Some(input);
            return;
        };
        let url = address(&input);
        self.error = None;
        if self.state.full {
            self.send(json!({"action":"navigate","tab":id,"url":url}));
        } else if let Err(error) = self.open_page(&id, url, (w, cx)) {
            self.error = Some(error);
        }
        cx.notify();
    }

    pub(super) fn open_page(
        &mut self,
        id: &str,
        url: String,
        (w, cx): (&mut Window, &mut Context<Self>),
    ) -> Result<(), String> {
        // 标签仍在初始化时只保留最后一个地址，避免旧网址先加载、抢焦点或触发下载。
        if url == "about:blank" && !self.pages.contains_key(id) {
            self.pending.remove(id);
            self.host.relays.remove(id);
            self.loading.remove(id);
            if self.state.active.as_deref() == Some(id) {
                self.sync_address(w, cx);
            }
        } else if let Some(pending) = self.pending.get_mut(id) {
            pending.url = url;
        } else if let Some(web) = self.pages.get(id) {
            web.read(cx).raw().load_url(&url).map_err(|e| e.to_string())?;
            self.loading.insert(id.to_owned());
        } else {
            self.mount_page((id.to_owned(), url), w, cx)?;
        }
        cx.notify();
        Ok(())
    }

    fn mount_page(
        &mut self,
        (id, url): (String, String),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        else {
            return Err("无法定位浏览器用户目录".into());
        };
        let profile = std::env::var_os("IYW_GPUI_BROWSER_PROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(home).join(".iyw-claw/browser/profiles/webview"));
        let owner = cx.weak_entity();
        let relay = transfer::Relay::new(self.events.clone());
        self.host.relays.insert(id.clone(), relay.clone());
        let configure = self.configure_page(id.clone(), relay);
        let tab = id.clone();
        let task = crate::web_mount::browser((profile, configure), (w, cx), move |result, _, cx| {
            let _ = owner.update(cx, |b, cx| {
                b.finish_mount(id, result, cx);
                cx.notify();
            });
        });
        self.pending.insert(tab, PendingPage { url, _building: Some(task) });
        Ok(())
    }

    fn configure_page(
        &self,
        id: String,
        relay: transfer::Relay,
    ) -> impl for<'a> FnOnce(wry::WebViewBuilder<'a>) -> wry::WebViewBuilder<'a> + 'static {
        let title_events = relay.clone();
        let load_events = relay.clone();
        let download_started = self.downloads.downgrade();
        let download_finished = self.downloads.downgrade();
        let download_start_events = relay.clone();
        let download_finish_events = relay.clone();
        let for_title = id.clone();
        let for_load = id.clone();
        let for_events = (id.clone(), relay);
        move |builder| {
            activity::observe(builder, for_events.0, for_events.1)
                .with_focused(false)
                .with_visible(false)
                .with_devtools(cfg!(windows))
                .with_navigation_handler(|u| allowed(&u))
                .with_download_callbacks(
                    move |_url, destination, handle| {
                        let accepted = download_started.begin(destination, handle);
                        if accepted {
                            let _ = download_start_events.try_send(super::Notice::DownloadsChanged);
                        }
                        accepted
                    },
                    move |id, _url, path, success| {
                        download_finished.finish(id, path, success);
                        let _ = download_finish_events.try_send(super::Notice::DownloadsChanged);
                    },
                )
                .with_document_title_changed_handler(move |title| {
                    let _ = title_events.try_send(Notice::Title(for_title.clone(), title));
                })
                .with_on_page_load_handler(move |event, url| {
                    if matches!(event, wry::PageLoadEvent::Finished) && allowed(&url) {
                        let _ = load_events.try_send(Notice::Page(for_load.clone(), url));
                    }
                })
        }
    }

    #[cfg(windows)]
    pub(super) fn track_page_bounds(&self, area: Div) -> Div {
        use gpui_kit::base::ElementExt;
        let viewport = self.host.page_bounds.clone();
        area.relative().on_prepaint(move |bounds, _, _| {
            if !bounds.is_empty() {
                viewport.set(bounds);
            }
        })
    }

    fn finish_mount(
        &mut self,
        id: String,
        result: Result<WebView, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(PendingPage { url, .. }) = self.pending.remove(&id) else {
            return;
        };
        let mut page = match result {
            Ok(page) => page,
            Err(error) => {
                self.loading.remove(&id);
                self.host.relays.remove(&id);
                self.error = Some(error);
                return;
            }
        };
        #[cfg(windows)]
        if !self.host.page_bounds.get().is_empty() {
            if let Err(error) = crate::web_mount::set_viewport(&page, self.host.page_bounds.get()) {
                self.loading.remove(&id);
                self.host.relays.remove(&id);
                self.error = Some(format!("无法设置网页显示区域：{error}"));
                return;
            }
        }
        self.loading.insert(id.clone());
        let active = self.visible && self.window_visible && self.state.active.as_ref() == Some(&id);
        if !active {
            crate::web_mount::memory_target(&page, false);
        }
        if !active
            || self.tools.covering()
            || self
                .owner
                .upgrade()
                .is_none_or(|s| s.read(cx).dialog_count > 0)
        {
            page.hide();
        }
        let view = cx.new(|_| page);
        self.pages.insert(id.clone(), view.clone());
        self.restore_site_data((id, view), url, cx);
    }
}
