use super::*;
use crate::{motion::DialogLayout, native_dialog::NativeDialog};
use connector_oauth::{Authorization, Authorized};
use serde::Deserialize;
use std::rc::Rc;

#[path = "market_connector_cli.rs"]
mod cli;

pub(super) fn label(key: &str) -> &'static str {
    crate::native_language::active_catalog()["ConnectorMarket"][key].as_str().unwrap_or_default()
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Check {
    pub(super) state: String,
    tool_count: Option<usize>,
}

impl Check {
    pub(super) fn feedback(&self) -> (&'static str, String) {
        let state = match self.state.as_str() {
            "ready" | "authentication_required" | "failed" => self.state.as_str(),
            _ => "unverified",
        };
        let status = label(&format!("connection_{state}"));
        let mut hint = label(&format!("connectionHint_{state}")).to_owned();
        if let Some(count) = self.tool_count {
            let count = label("toolCount").replace("{count}", &count.to_string());
            hint.push_str(&format!(" · {count}"));
        }
        (status, hint)
    }
}

pub(super) enum Action {
    Configure,
    Manage,
}
impl EventEmitter<Action> for Setup {}

enum Phase {
    Checking,
    Browser(Entity<Authorization>),
    Terminal(Entity<cli::Login>),
    Result(Result<Check, String>),
}

pub(super) struct Setup {
    market: WeakEntity<Market>,
    modal: WeakEntity<NativeDialog>,
    api: Service,
    server: String,
    name: Option<String>,
    browser: bool,
    phase: Phase,
}

impl Market {
    pub(super) fn login_connector(&self, server: String, w: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.owner.upgrade() else { return };
        if !owner.read(cx).home.account.profile.logged_in {
            return;
        }
        let modal = owner.update(cx, |s, cx| {
            s.open_native_dialog(
                (
                    DialogLayout::SkillInventory,
                    label("cliLogin"),
                    Rc::new(|_, _| div().into_any_element()),
                    Rc::new(|_| true),
                ),
                w,
                cx,
            )
        });
        let request = (cx.weak_entity(), self.api.clone(), modal.downgrade());
        let form = cx.new(|_| Setup::new(request, (server, None, false)));
        form.update(cx, |s, cx| s.start((&owner, true), w, cx));
        modal.update(cx, |s, _| s.body = Rc::new(move |_, _| form.clone().into_any_element()));
    }
}

impl Setup {
    pub(super) fn new(
        (market, api, modal): (WeakEntity<Market>, Service, WeakEntity<NativeDialog>),
        (server, name, browser): (String, Option<String>, bool),
    ) -> Self {
        Self { market, api, server, name, browser, modal, phase: Phase::Checking }
    }

    pub(super) fn start(
        &mut self,
        (owner, authorize): (&Entity<Workspace>, bool),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.subscribe_in(owner, w, |s, _, _: &crate::announcement::AccountChanged, w, cx| {
            s.phase = Phase::Checking;
            NativeDialog::dismiss(&s.modal, w, cx);
        })
        .detach();
        if authorize {
            self.authorize(w, cx);
        } else {
            self.verify(true, w, cx);
        }
    }

    fn authorize(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let request = (self.api.clone(), self.server.clone());
        let modal = self.modal.clone();
        self.phase = if self.browser {
            let auth = cx.new(|cx| Authorization::embedded(request, modal, cx));
            cx.subscribe_in(&auth, w, |s, _, _: &Authorized, w, cx| s.verify(false, w, cx)).detach();
            Phase::Browser(auth)
        } else {
            let login = cx.new(|cx| cli::Login::new(request, modal, cx));
            cx.subscribe_in(&login, w, |s, _, check: &Check, w, cx| {
                s.checked(Ok(check.clone()), w, cx);
            })
            .detach();
            login.update(cx, |s, cx| s.start(w, cx));
            Phase::Terminal(login)
        };
        cx.notify();
    }

    fn verify(&mut self, auto_login: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.phase = Phase::Checking;
        let input = json!({"serverId": self.server});
        let check = self.api.read_async::<Check>(cx.background_executor(), "mcp_connector_check", input);
        cx.spawn_in(w, async move |panel, cx| {
            let result = check.await.map_err(|error| crate::request_error::sanitize(&error));
            let _ = panel.update_in(cx, |s, w, cx| {
                if !s.active(cx) || !matches!(s.phase, Phase::Checking) {
                    return;
                }
                if auto_login && result.as_ref().is_ok_and(|check| check.state == "authentication_required") {
                    s.authorize(w, cx);
                } else {
                    s.checked(result, w, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn active(&self, cx: &App) -> bool {
        self.modal.upgrade().is_some_and(|dialog| !dialog.read(cx).is_closing())
    }

    fn checked(&mut self, result: Result<Check, String>, w: &mut Window, cx: &mut Context<Self>) {
        if !self.active(cx) {
            return;
        }
        let _ = self.market.update(cx, |market, cx| {
            market.apply_connector_check(self.server.clone(), result.clone(), cx);
        });
        if self.name.is_some() {
            let _ = self.modal.update(cx, |dialog, cx| dialog.focus(w, cx));
            self.phase = Phase::Result(result);
            cx.notify();
        }
    }

    fn content(&self, cx: &Context<Self>) -> AnyElement {
        let c = Colors::get(cx);
        let status = div().id("connector-setup-status").role(Role::Status);
        match &self.phase {
            Phase::Checking => status.child(label("checkingConnection")).into_any_element(),
            Phase::Terminal(login) => login.clone().into_any_element(),
            Phase::Browser(auth) => auth.clone().into_any_element(),
            Phase::Result(Ok(check)) => {
                let (title, hint) = check.feedback();
                v_flex()
                    .gap_2()
                    .child(status.child(title))
                    .child(div().text_color(c.muted_fg).child(hint))
                    .into_any_element()
            }
            Phase::Result(Err(error)) => v_flex()
                .gap_2()
                .child(status.child(label("setupIncomplete")))
                .child(div().text_color(c.danger()).child(error.clone()))
                .into_any_element(),
        }
    }

    fn close_button(&self, ready: bool, cx: &Context<Self>) -> Button {
        let standalone = self.name.is_none();
        let close = if ready || standalone { "close" } else { "finishLater" };
        Button::new("close-setup")
            .outline()
            .rounded_full()
            .h_9()
            .label(label(close))
            .when(standalone, |b| b.w_full())
            .on_click(cx.listener(|s, _, w, cx| NativeDialog::dismiss(&s.modal, w, cx)))
    }

    fn footer(&self, w: &Window, cx: &Context<Self>) -> Div {
        let ready = matches!(&self.phase, Phase::Result(Ok(check)) if check.state == "ready");
        let footer = crate::dialog_controls::Metrics::new(1., cx)
            .footer(w)
            .flex_wrap()
            .flex_shrink_0()
            .child(self.close_button(ready, cx));
        if !matches!(self.phase, Phase::Result(_)) {
            return footer;
        }
        let footer = footer.child(
            Button::new("edit-connector")
                .outline()
                .rounded_full()
                .h_9()
                .label(label("configure"))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(Action::Configure))),
        );
        if ready {
            return footer.child(
                Button::new("manage-connected")
                    .primary()
                    .rounded_full()
                    .h_9()
                    .label(label("manageInstalled"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Action::Manage))),
            );
        }
        footer
            .child(
                Button::new("recheck-connector")
                    .outline()
                    .rounded_full()
                    .h_9()
                    .label(label("checkConnection"))
                    .on_click(cx.listener(|s, _, w, cx| s.verify(false, w, cx))),
            )
            .child(
                Button::new("authorize-connector")
                    .primary()
                    .rounded_full()
                    .h_9()
                    .label(label("continueSetup"))
                    .on_click(cx.listener(|s, _, w, cx| s.authorize(w, cx))),
            )
    }
}

impl Render for Setup {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.name.clone().unwrap_or_else(|| label("cliLogin").into());
        let hint = label(if self.name.is_some() { "setupHint" } else { "cliHint" });
        let header = v_flex()
            .gap_1p5()
            .pr_10()
            .flex_shrink_0()
            .child(div().text_lg().font_weight(FontWeight::MEDIUM).child(title))
            .child(div().text_color(Colors::get(cx).muted_fg).child(hint));
        v_flex()
            .relative()
            .min_w_0()
            .w_full()
            .text_sm()
            .max_h(w.viewport_size().height * 0.9)
            .child(
                v_flex()
                    .id("connector-setup")
                    .overflow_y_scroll()
                    .min_h_0()
                    .gap_6()
                    .p_6()
                    .child(header)
                    .child(self.content(cx)),
            )
            .child(div().px_6().pb_6().flex_shrink_0().child(self.footer(w, cx)))
            .child(crate::dialog_controls::Metrics::new(1., cx).close())
    }
}
