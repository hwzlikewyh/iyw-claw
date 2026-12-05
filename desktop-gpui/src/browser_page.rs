use super::*;
use std::path::PathBuf;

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
fn allowed(url: &str) -> bool {
    url == "about:blank"
        || url::Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
}

impl Browser {
    pub(super) fn navigate(&mut self, input: String, w: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.state.active.clone() else {
            return;
        };
        let url = address(&input);
        self.error = None;
        if let Some(web) = self.pages.get(&id) {
            if let Err(e) = web.read(cx).raw().load_url(&url) {
                self.error = Some(e.to_string());
            }
        } else if self.pending.insert(id.clone()) {
            self.mount_page(id, url, w, cx);
        }
        cx.notify();
    }
    fn mount_page(&self, id: String, url: String, w: &mut Window, cx: &mut Context<Self>) {
        let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        else {
            return;
        };
        let profile = PathBuf::from(home).join(".iyw-claw/browser/profiles/webview");
        let owner = cx.weak_entity();
        let title_events = self.events.clone();
        let load_events = self.events.clone();
        let for_title = id.clone();
        let for_load = id.clone();
        crate::web_mount::browser(
            profile,
            move |builder| {
                builder
                    .with_url(url)
                    .with_devtools(false)
                    .with_navigation_handler(|u| allowed(&u))
                    .with_document_title_changed_handler(move |title| {
                        let _ = title_events.try_send(Notice::Title(for_title.clone(), title));
                    })
                    .with_on_page_load_handler(move |event, url| {
                        if matches!(event, wry::PageLoadEvent::Finished) && allowed(&url) {
                            let _ = load_events.try_send(Notice::Page(for_load.clone(), url));
                        }
                    })
            },
            w,
            cx,
            move |result, _, cx| {
                let _ = owner.update(cx, |b, cx| {
                    b.pending.remove(&id);
                    if !b.state.tabs.iter().any(|t| t.id == id) {
                        return;
                    }
                    match result {
                        Ok(mut page) => {
                            if !b.visible || b.state.active.as_ref() != Some(&id) {
                                crate::web_mount::memory_target(&page, false);
                            }
                            if !b.visible
                                || b.state.active.as_ref() != Some(&id)
                                || b.owner
                                    .upgrade()
                                    .is_none_or(|s| s.read(cx).dialog_count > 0)
                            {
                                page.hide();
                            }
                            b.pages.insert(id, cx.new(|_| page));
                        }
                        Err(error) => b.error = Some(error),
                    };
                    cx.notify();
                });
            },
        );
    }
}
