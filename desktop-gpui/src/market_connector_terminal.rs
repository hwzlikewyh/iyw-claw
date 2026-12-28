use super::*;
use std::time::Duration;

const LOAD_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_EVENT_SIZE: usize = 16 * 1024;
const PANEL: &str = "/workspace/panel";

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Message {
    Ready,
    Authorize,
    Exit,
    Error,
    Close,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    view: String,
    action: Message,
    url: Option<String>,
}

impl Login {
    pub(super) fn mount_terminal(&mut self, w: &Window, cx: &mut Context<Self>) -> Result<(), String> {
        let builder = self.builder(w, cx)?;
        let owner = cx.weak_entity();
        let id = self.view.clone();
        self.mount = Some(crate::web_mount::preview(builder, (w, cx), move |result, _, cx| {
            let _ = owner.update(cx, |s, cx| {
                if !s.active(&id, cx) || s.stage != Stage::Loading {
                    return;
                }
                match result {
                    Ok(mut web) => {
                        web.hide();
                        s.web = Some(cx.new(|_| web));
                        // WebView 异步挂载和页面订阅就绪没有固定顺序。
                        s.begin(cx);
                        cx.notify();
                    }
                    Err(_) => s.fail("登录终端加载失败，请重试。".into(), cx),
                }
            });
        }));
        let id = self.view.clone();
        self.timeout = Some(cx.spawn(async move |login, cx| {
            cx.background_executor().timer(LOAD_TIMEOUT).await;
            let _ = login.update(cx, |s, cx| {
                if s.active(&id, cx) && s.stage == Stage::Loading {
                    s.fail("登录终端加载超时，请重试。".into(), cx);
                }
            });
        }));
        Ok(())
    }

    fn builder(&self, w: &Window, cx: &Context<Self>) -> Result<wry::WebViewBuilder<'static>, String> {
        let id = self.view.clone();
        let route = format!("{}{PANEL}?section=connector-terminal&view={id}", self.api.origin);
        let origin = url::Url::parse(&route).map_err(|e| e.to_string())?.origin();
        let owner = cx.weak_entity();
        let context = w.to_async(cx);
        Ok(self.api.panel_builder(&route, cx)?.with_visible(false).with_focused(false).with_ipc_handler(
            move |req| {
                if req.body().len() > MAX_EVENT_SIZE {
                    return;
                }
                let Ok(source) = url::Url::parse(&req.uri().to_string()) else { return };
                if source.origin() != origin || source.path().trim_end_matches('/') != PANEL {
                    return;
                }
                let Ok(event) = serde_json::from_str::<Event>(req.body()) else { return };
                if event.view != id {
                    return;
                }
                let login = owner.clone();
                context
                    .spawn(async move |cx| {
                        let _ = login.update_in(cx, |s, w, cx| s.handle(event, w, cx));
                    })
                    .detach();
            },
        ))
    }

    fn handle(&mut self, event: Event, w: &mut Window, cx: &mut Context<Self>) {
        if !self.active(&event.view, cx) {
            return;
        }
        let live = matches!(self.stage, Stage::Starting | Stage::Running);
        match event.action {
            Message::Ready => {
                self.ready = true;
                self.begin(cx);
            }
            Message::Close => NativeDialog::dismiss(&self.modal, w, cx),
            Message::Error if matches!(self.stage, Stage::Starting | Stage::Loading) => {
                self.fail("登录终端初始化失败，请重试。".into(), cx);
            }
            Message::Exit if live => {
                self.exited = true;
                if self.stage == Stage::Running {
                    self.finish(false, cx);
                }
            }
            Message::Authorize if live && !self.exited => {
                let Some(link) = event.url.as_deref().and_then(connector_oauth::authorization_url) else {
                    return;
                };
                if self.link.as_deref() == Some(link) {
                    return;
                }
                cx.open_url(link);
                self.link = event.url;
                cx.notify();
            }
            _ => {}
        }
    }

    pub(super) fn terminal_view(&self, web: &Entity<WebView>, w: &Window) -> Div {
        let height = (w.viewport_size().height * 0.45).min(w.rem_size() * 22.).max(w.rem_size() * 10.);
        let surface = div()
            .relative()
            .w_full()
            .h(height)
            .flex_shrink_0()
            .rounded_md()
            .overflow_hidden()
            .child(web.clone());
        #[cfg(windows)]
        let surface = surface.child(crate::webview_corners::clip(
            web.clone(),
            crate::webview_corners::Corners::All(6.),
            (self.stamp.clone(), None),
        ));
        surface
    }
}
