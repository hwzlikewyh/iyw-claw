use super::*;

impl Workspace {
    pub(crate) fn open_browser_url(&mut self, url: String, w: &mut Window, cx: &mut Context<Self>) {
        if crate::display_preferences::Display::browser_hidden(cx) {
            self.status = "请在常规设置中启用内置浏览器。".into();
            cx.notify();
            return;
        }
        if self.browser.is_none() {
            self.toggle_browser(w, cx);
        }
        if let Some(browser) = &self.browser {
            browser.update(cx, |b, cx| {
                b.set_open(true, w, cx);
                if b.state.active.is_some() {
                    b.navigate(url, w, cx);
                } else {
                    if b.initialized && b.link_url.is_none() {
                        b.request_tab();
                    }
                    b.link_url = Some(url);
                }
            });
            cx.notify();
        }
    }
    pub(crate) fn set_browser_visibility(
        &mut self,
        visible: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut display = crate::display_preferences::Display::current(cx);
        display.hide_browser = !visible;
        display.persist()?;
        cx.set_global(display);
        if !visible {
            self.browser.take();
        }
        if let Some(aux) = &self.auxiliary {
            aux.read(cx).sync_browser_visibility(visible, cx);
        }
        cx.notify();
        Ok(())
    }
    pub(crate) fn toggle_browser(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_count > 0 || crate::display_preferences::Display::browser_hidden(cx) {
            return;
        }
        if let Some(browser) = &self.browser {
            browser.update(cx, |b, cx| {
                let opening = !b.visible;
                b.set_open(opening, w, cx);
                if opening && b.initialized && b.state.tabs.is_empty() && !b.disconnected {
                    b.request_tab();
                }
            });
        } else if let Some(api) = self.api.clone() {
            let owner = cx.weak_entity();
            let downloads = self.browser_downloads.clone();
            self.browser = Some(cx.new(|cx| Browser::new((owner, api, downloads), None, (w, cx))));
        }
        cx.notify();
    }
}
