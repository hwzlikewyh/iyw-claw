use super::*;
use crate::{motion::DialogLayout, native_dialog::NativeDialog};
use serde::Deserialize;
use std::{rc::Rc, time::Duration};

const RECHECK: Duration = Duration::from_secs(1);
const TITLE: &str = "授权 / 重新授权";

#[derive(Deserialize)]
struct Status {
    id: String,
    state: String,
    authorization_url: Option<String>,
    error: Option<String>,
}

struct Authorization {
    api: Service,
    server: String,
    market: WeakEntity<Market>,
    modal: Option<WeakEntity<NativeDialog>>,
    status: Option<Status>,
    error: Option<String>,
    running: bool,
    opened: Option<String>,
}

impl Market {
    pub(super) fn authorize_connector(&mut self, server: String, w: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.owner.upgrade() else { return };
        if !owner.read(cx).home.account.profile.logged_in { return; }
        let market = cx.weak_entity();
        let form = cx.new(|cx| {
            cx.on_release(|auth: &mut Authorization, cx| auth.release(cx)).detach();
            Authorization {
                server, market, modal: None, status: None, api: self.api.clone(),
                error: None, running: false, opened: None,
            }
        });
        let body = form.clone();
        let modal = owner.update(cx, |s, cx| s.open_native_dialog((
            DialogLayout::Standard, TITLE,
            Rc::new(move |_, _| body.clone().into_any_element()),
            Rc::new(|_| true),
        ), w, cx));
        form.update(cx, |s, cx| {
            s.modal = Some(modal.downgrade());
            s.begin(cx);
        });
    }
}

impl Authorization {
    fn release(&mut self, cx: &mut App) {
        if let Some(status) = self.status.take().filter(Status::active) {
            cancel(&self.api, &status.id, cx);
        }
        let server = self.server.clone();
        let page = self.market.clone();
        cx.defer(move |cx| {
            let _ = page.update(cx, |s, cx| s.inspect_connector(server, false, cx));
        });
    }

    fn begin(&mut self, cx: &mut Context<Self>) {
        if self.running { return; }
        self.error = None;
        self.opened = None;
        self.running = true;
        let api = self.api.clone();
        let previous = self.status.take().filter(Status::active);
        let server = self.server.clone();
        cx.spawn(async move |form, cx| {
            if let Some(old) = previous {
                let _ = api.read_async::<Value>(cx.background_executor(), "mcp_oauth_cancel", json!({"attemptId":old.id})).await;
            }
            if form.upgrade().is_none() { return; }
            let mut response = api.read_async::<Status>(cx.background_executor(), "mcp_oauth_begin", json!({"serverId":server})).await;
            loop {
                let attempt = response.as_ref().ok().filter(|v| v.active()).map(|v| v.id.clone());
                let accepted = form.update(cx, |s, cx| s.accept(response, cx));
                let Some(id) = attempt else { break };
                if !matches!(accepted, Ok(true)) {
                    let _ = api.read_async::<Value>(cx.background_executor(), "mcp_oauth_cancel", json!({"attemptId":id})).await;
                    break;
                }
                cx.background_executor().timer(RECHECK).await;
                if form.upgrade().is_none() { break; }
                response = api.read_async::<Status>(cx.background_executor(), "mcp_oauth_status", json!({"attemptId":id})).await;
            }
        }).detach();
        cx.notify();
    }

    fn accept(&mut self, response: Result<Status, String>, cx: &mut Context<Self>) -> bool {
        if self.modal.as_ref().and_then(|v| v.upgrade()).is_none_or(|m| m.read(cx).is_closing()) {
            return false;
        }
        match response {
            Ok(status) => {
                self.running = status.active();
                if let Some(url) = status.url().filter(|url| Some(*url) != self.opened.as_deref()) {
                    cx.open_url(url);
                    self.opened = Some(url.to_owned());
                }
                self.error = status.error.as_deref().map(crate::request_error::sanitize);
                self.status = Some(status);
            }
            Err(message) => {
                self.running = false;
                self.error = Some(crate::request_error::sanitize(&message));
            }
        }
        cx.notify();
        self.running
    }

    fn close(&self, w: &mut Window, cx: &mut App) {
        if let Some(modal) = &self.modal { NativeDialog::dismiss(modal, w, cx); }
    }
}

impl Status {
    fn active(&self) -> bool { matches!(self.state.as_str(), "starting" | "pending") }
    fn url(&self) -> Option<&str> {
        if self.state != "pending" { return None; }
        let value = self.authorization_url.as_deref()?;
        let url = url::Url::parse(value).ok()?;
        (matches!(url.scheme(), "https" | "http") && url.has_host() && url.username().is_empty()
            && url.password().is_none()).then_some(value)
    }
    fn label(&self) -> &'static str {
        match self.state.as_str() {
            "pending" => "请打开授权页面并完成登录，结果会自动更新。",
            "completed" => "授权成功。请返回对话开启连接器，已有连接需重连。",
            "cancelled" => "授权已取消",
            "expired" => "授权已过期，请重新开始登录。",
            "starting" => "正在准备授权…",
            _ => "授权失败或已超时",
        }
    }
}

impl Render for Authorization {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let state = self.status.as_ref();
        let retry = !self.running && state.is_none_or(|v| v.state != "completed");
        let label = state.map_or(if retry { "授权失败" } else { "正在准备授权…" }, Status::label);
        v_flex().relative().p_6().gap_6().text_sm()
            .child(v_flex().gap_1p5().child(div().pr_10().text_lg().font_weight(FontWeight::MEDIUM).child(TITLE))
                .child(div().text_color(c.muted_fg).child("通过系统浏览器完成服务端授权。凭据由内置星河保存，不会上传到市场。")))
            .child(div().id("connector-auth-status").role(Role::Status).child(label))
            .when_some(self.error.as_ref(), |v, e| v.child(div().text_color(c.danger()).child(e.clone())))
            .when_some(state.and_then(Status::url).map(str::to_owned), |v, url| v.child(
                Button::new("open-connector-auth").primary().rounded_full().h_9().label("打开授权页面")
                    .on_click(move |_, _, cx| cx.open_url(&url))))
            .when(retry, |v| v.child(Button::new("retry-connector-auth").primary().rounded_full().h_9()
                .label("重新发起授权").on_click(cx.listener(|s, _, _, cx| s.begin(cx)))))
            .child(Button::new("close-connector-auth").outline().rounded_full().h_9().label("关闭")
                .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))))
            .child(Button::new("dismiss-connector-auth").absolute().right_4().top_4().ghost().rounded_full()
                .size_8().icon(crate::sidebar_controls::icon(include_bytes!("../assets/dialog/X.svg"), 16.))
                .tooltip("关闭").accessibility_label("关闭授权")
                .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))))
    }
}

fn cancel(api: &Service, id: &str, cx: &App) {
    api.read_async::<Value>(cx.background_executor(), "mcp_oauth_cancel", json!({"attemptId":id})).detach();
}
