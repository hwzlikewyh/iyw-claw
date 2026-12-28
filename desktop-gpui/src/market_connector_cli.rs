use super::*;
use gpui_webview::WebView;

#[path = "market_connector_terminal.rs"]
mod terminal;

#[derive(PartialEq, Eq)]
enum Stage {
    Idle,
    Loading,
    Starting,
    Running,
    Checking,
    Restarting,
    Finished,
}

pub(super) struct Login {
    api: Service,
    server: String,
    modal: WeakEntity<NativeDialog>,
    view: String,
    stage: Stage,
    ready: bool,
    exited: bool,
    mount: Option<Task<()>>,
    timeout: Option<Task<()>>,
    web: Option<Entity<WebView>>,
    #[cfg(windows)]
    stamp: crate::webview_corners::ClipStamp,
    link: Option<String>,
    error: Option<String>,
    check: Option<Check>,
}
impl EventEmitter<Check> for Login {}

impl Login {
    pub(super) fn new(
        (api, server): (Service, String),
        modal: WeakEntity<NativeDialog>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.on_release(|s, cx| s.release(cx)).detach();
        Self {
            api,
            server,
            modal,
            view: String::new(),
            stage: Stage::Idle,
            ready: false,
            exited: false,
            mount: None,
            timeout: None,
            web: None,
            link: None,
            error: None,
            check: None,
            #[cfg(windows)]
            stamp: Default::default(),
        }
    }

    fn active(&self, id: &str, cx: &App) -> bool {
        !self.view.is_empty()
            && self.view == id
            && self.modal.upgrade().is_some_and(|m| !m.read(cx).is_closing())
    }

    pub(super) fn start(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.stage != Stage::Idle {
            return;
        }
        self.view = uuid::Uuid::new_v4().to_string();
        self.stage = Stage::Loading;
        self.error = None;
        self.check = None;
        self.ready = false;
        self.exited = false;
        if self.mount_terminal(w, cx).is_err() {
            self.fail("登录终端加载失败，请重试。".into(), cx);
        }
        cx.notify();
    }

    fn begin(&mut self, cx: &mut Context<Self>) {
        if self.stage != Stage::Loading || !self.ready || self.web.is_none() {
            return;
        }
        self.timeout = None;
        self.stage = Stage::Starting;
        let api = self.api.clone();
        let id = self.view.clone();
        let args = json!({"serverId": self.server, "terminalId": terminal_id(&id)});
        let request = api.read_async::<Value>(cx.background_executor(), "mcp_cli_begin", args);
        // 关闭可能早于后台登记进程，回执到达后仍需按原终端标识回收。
        cx.spawn(async move |login, cx| {
            let response = request.await;
            let accepted = login.update(cx, |s, cx| {
                if !s.active(&id, cx) || s.stage != Stage::Starting {
                    return false;
                }
                if let Err(error) = response {
                    s.fail(crate::request_error::sanitize(&error), cx);
                } else {
                    s.started(cx);
                }
                true
            });
            if !matches!(accepted, Ok(true)) {
                cancel(&api, &id, cx.background_executor()).detach();
            }
        })
        .detach();
        cx.notify();
    }

    fn started(&mut self, cx: &mut Context<Self>) {
        let script = "window.dispatchEvent(new Event('gpui-connector-started'))";
        if self.web.as_ref().is_none_or(|web| web.read(cx).raw().evaluate_script(script).is_err()) {
            self.fail("登录终端响应失败，请重试。".into(), cx);
            return;
        }
        self.stage = Stage::Running;
        if self.exited {
            self.finish(false, cx);
        }
        cx.notify();
    }

    fn finish(&mut self, restart: bool, cx: &mut Context<Self>) {
        if !matches!(self.stage, Stage::Running | Stage::Finished) {
            return;
        }
        self.stage = if restart { Stage::Restarting } else { Stage::Checking };
        self.error = None;
        self.check = None;
        let id = self.view.clone();
        let stop = cancel(&self.api, &id, cx.background_executor());
        cx.spawn(async move |login, cx| {
            let result = stop.await;
            let Ok(Some(check)) = login.update(cx, |s, cx| {
                if !s.active(&id, cx) {
                    return None;
                }
                if let Err(error) = result {
                    s.error = Some(crate::request_error::sanitize(&error));
                    s.stage = Stage::Running;
                    cx.notify();
                    return None;
                }
                if restart {
                    s.stage = Stage::Finished;
                    s.release(cx);
                    cx.notify();
                    return None;
                }
                let args = json!({"serverId": s.server});
                Some(s.api.read_async::<Check>(cx.background_executor(), "mcp_connector_check", args))
            }) else {
                return;
            };
            let result = check.await;
            let _ = login.update(cx, |s, cx| {
                if !s.active(&id, cx) {
                    return;
                }
                s.accept_check(result, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn accept_check(&mut self, result: Result<Check, String>, cx: &mut Context<Self>) {
        self.stage = Stage::Finished;
        match result {
            Ok(check) => {
                self.check = Some(check.clone());
                cx.emit(check);
            }
            Err(error) => self.error = Some(crate::request_error::sanitize(&error)),
        }
        cx.notify();
    }

    fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        eprintln!("连接器登录终端启动失败");
        self.release(cx);
        self.error = Some(message);
        cx.notify();
    }

    fn release(&mut self, cx: &mut App) {
        if !matches!(self.stage, Stage::Idle | Stage::Loading | Stage::Finished) {
            cancel(&self.api, &self.view, cx.background_executor()).detach();
        }
        self.stage = Stage::Idle;
        self.view.clear();
        self.link = None;
        self.mount = None;
        self.timeout = None;
        if let Some(web) = self.web.take() {
            web.update(cx, |web, _| web.hide());
        }
        #[cfg(windows)]
        self.stamp.set(None);
    }

    fn controls(&self, cx: &Context<Self>) -> Div {
        let buttons = h_flex().gap_2().flex_wrap().flex_shrink_0();
        if self.stage == Stage::Idle {
            return buttons.child(
                Button::new("start-cli")
                    .primary()
                    .rounded_full()
                    .h_9()
                    .label(label("cliStart"))
                    .on_click(cx.listener(|s, _, w, cx| s.start(w, cx))),
            );
        }
        let disabled = !matches!(self.stage, Stage::Running | Stage::Finished);
        buttons
            .child(
                Button::new("verify-cli")
                    .primary()
                    .rounded_full()
                    .h_9()
                    .label(label("cliVerify"))
                    .disabled(disabled)
                    .on_click(cx.listener(|s, _, _, cx| s.finish(false, cx))),
            )
            .child(
                Button::new("restart-cli")
                    .outline()
                    .rounded_full()
                    .h_9()
                    .label(label("cliRestart"))
                    .disabled(disabled)
                    .on_click(cx.listener(|s, _, _, cx| s.finish(true, cx))),
            )
    }
}

fn terminal_id(view: &str) -> String {
    format!("mcp-cli-{view}")
}

fn cancel(api: &Service, id: &str, executor: &BackgroundExecutor) -> Task<Result<Value, String>> {
    api.read_async(executor, "mcp_cli_cancel", json!({"terminalId": terminal_id(id)}))
}

impl Render for Login {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(web) = &self.web {
            if !web.read(cx).visible() {
                web.update(cx, |web, _| web.show());
            }
        }
        let status = match self.stage {
            Stage::Checking => label("checkingConnection"),
            Stage::Loading | Stage::Starting => "正在启动登录终端…",
            Stage::Restarting => "正在结束本次登录…",
            _ => self.check.as_ref().map_or_else(|| label("cliNotVerified"), |check| check.feedback().0),
        };
        v_flex()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .gap_4()
            .when_some(self.web.as_ref(), |v, web| v.child(self.terminal_view(web, w)))
            .when_some(self.link.as_deref(), |v, link| {
                v.child(connector_oauth::link_panel(link, Some(label("cliAuthUrlHint")), cx))
            })
            .child(div().id("cli-status").role(Role::Status).child(status))
            .when_some(self.error.as_ref(), |v, error| {
                v.child(div().text_color(Colors::get(cx).danger()).child(error.clone()))
            })
            .child(self.controls(cx))
    }
}
