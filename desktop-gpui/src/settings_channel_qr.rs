use super::*;
use gpui_kit::component::Sizable;
use std::sync::Arc;
const MAX_FAILURES: u8 = 5;
pub(super) struct Qr {
    host: Host,
    channel: Value,
    variant: Option<&'static str>,
    setup: Option<WeakEntity<setup::Setup>>,
    session: Option<String>,
    status: String,
    error: Option<String>,
    error_code: String,
    image: Option<Arc<RenderImage>>,
    verify: Entity<InputState>,
    generation: u64,
    failures: u8,
    retry: Duration,
    polling: bool,
    task: Option<Task<()>>,
    side: i32,
}
impl Qr {
    pub(super) fn open(
        (host, channel, variant, setup): (
            Host,
            Value,
            Option<&'static str>,
            Option<WeakEntity<setup::Setup>>,
        ),
        w: &mut Window,
        cx: &mut App,
    ) {
        let title = label(&["qr", "title"]).replace(
            "{channel}",
            &type_label(channel["channel_type"].as_str().unwrap_or_default()),
        );
        let view = cx.new(|cx| Self::new((host, channel, variant, setup), w, cx));
        w.open_dialog(cx, move |dialog, _, _| {
            let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
            dialog.title(title.clone()).w(px(384.)).child(view.clone())
        });
    }
    fn new(
        (host, channel, variant, setup): (
            Host,
            Value,
            Option<&'static str>,
            Option<WeakEntity<setup::Setup>>,
        ),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let verify = cx
            .new(|cx| InputState::new(w, cx).placeholder(label(&["qr", "verifyCodePlaceholder"])));
        cx.subscribe_in(&verify, w, |s, _, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                s.poll(true, w, cx);
            }
            cx.notify();
        })
        .detach();
        cx.on_release(|s: &mut Self, cx| {
            if let Some(image) = s.image.take() {
                cx.drop_image(image, None);
            }
            if s.status != "connected" {
                s.cancel(cx);
            }
        })
        .detach();
        let mut s = Self {
            host,
            channel,
            variant,
            setup,
            session: None,
            status: "loading".into(),
            error: None,
            error_code: String::new(),
            image: None,
            verify,
            generation: 0,
            failures: 0,
            retry: Duration::from_secs(3),
            polling: false,
            task: None,
            side: (192. * w.scale_factor()).round() as i32,
        };
        s.start(w, cx);
        s
    }
    fn cancel(&mut self, cx: &App) {
        if let Some(session) = self.session.take() {
            cancel_session(self.host.api.clone(), session, cx.background_executor());
        }
    }
    fn start(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.cancel(cx);
        self.task = None;
        self.generation += 1;
        self.status = "loading".into();
        self.error = None;
        self.error_code.clear();
        self.failures = 0;
        self.polling = false;
        if let Some(image) = self.image.take() {
            cx.drop_image(image, None);
        }
        let (api, params, generation, renderer, side) = (
            self.host.api.clone(),
            json!({"channelId":self.channel["id"],"channelType":self.channel["channel_type"],"variant":self.variant}),
            self.generation,
            cx.svg_renderer().clone(),
            self.side,
        );
        cx.spawn_in(w, async move |view, cx| {
            let client = api.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let session = client.call::<Value>("start_chat_channel_qr", params)?;
                    let image = crate::native_qr::render(
                        session["qrContent"].as_str().unwrap_or_default(),
                        renderer,
                        side,
                    );
                    Ok::<_, String>((session, image))
                })
                .await;
            let session = result
                .as_ref()
                .ok()
                .and_then(|(v, _)| v["sessionId"].as_str())
                .map(str::to_owned);
            let applied = view
                .update_in(cx, |s, w, cx| {
                    if s.generation != generation {
                        return false;
                    }
                    match result {
                        Ok((session, image)) => {
                            s.session = session["sessionId"].as_str().map(str::to_owned);
                            s.status = text_value(&session, "status");
                            s.retry = Duration::from_millis(
                                session["retryAfterMs"].as_u64().unwrap_or(3000),
                            );
                            match image {
                                Ok(image) => s.image = Some(image),
                                Err(error) => {
                                    s.error = Some(error);
                                    s.status = "error".into();
                                }
                            }
                            if !terminal(&s.status) {
                                s.schedule(w, cx);
                            }
                        }
                        Err(error) => {
                            s.status = "error".into();
                            s.error = Some(error);
                        }
                    }
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !applied {
                if let Some(session) = session {
                    cancel_session(api, session, cx.background_executor());
                }
            }
        })
        .detach();
        cx.notify();
    }
    fn schedule(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let delay = self.retry;
        self.task = Some(cx.spawn_in(w, async move |view, cx| {
            cx.background_executor().timer(delay).await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.task = None;
                s.poll(false, w, cx);
            });
        }));
    }
    fn poll(&mut self, verify: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.polling {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        let code = verify.then(|| self.verify.read(cx).value().trim().to_owned());
        if code.as_ref().is_some_and(String::is_empty) {
            return;
        }
        self.task = None;
        self.polling = true;
        let (api, generation) = (self.host.api.clone(), self.generation);
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Value>(
                        "poll_chat_channel_qr",
                        json!({"sessionId":session,"verifyCode":code}),
                    )
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                if s.generation != generation {
                    return;
                }
                s.polling = false;
                match result {
                    Ok(value) => {
                        if s.session.as_deref() != value["sessionId"].as_str() {
                            return;
                        }
                        s.failures = 0;
                        s.error = None;
                        s.status = text_value(&value, "status");
                        s.error_code = text_value(&value, "errorCode");
                        s.retry =
                            Duration::from_millis(value["retryAfterMs"].as_u64().unwrap_or(3000));
                        if s.error_code == "credential_commit_failed" {
                            s.check_saved_credential(cx);
                        }
                        if s.status == "connected" {
                            s.connected(w, cx);
                        } else if !terminal(&s.status) && s.error_code != "verify_code_required" {
                            s.schedule(w, cx);
                        }
                    }
                    Err(error) => {
                        s.failures += 1;
                        if s.failures < MAX_FAILURES {
                            s.schedule(w, cx);
                        } else {
                            s.status = "error".into();
                            s.error = Some(error);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn check_saved_credential(&self, cx: &mut Context<Self>) {
        let generation=self.generation;
        let task=self.host.api.read_async::<bool>(cx.background_executor(),
            "get_chat_channel_has_token",json!({"channelId":self.channel["id"]}));
        cx.spawn(async move |view,cx| {
            let saved=task.await;
            let _=view.update(cx,|s,cx| {
                if s.generation!=generation || s.error_code!="credential_commit_failed" {return;}
                s.error=Some(match saved {
                    Ok(true)=>label(&["qr","status","credential_commit_failed"]),
                    Ok(false)=>if crate::native_language::english(){
                        "Authorization succeeded, but the credential could not be saved. Fix credential storage and scan again.".into()
                    }else{"微信授权已返回，但凭据未能保存。请修复凭据存储后重新扫码。".into()},
                    Err(_)=>if crate::native_language::english(){
                        "Authorization could not be completed. Credential storage status could not be checked. Try again when the service is available.".into()
                    }else{"授权未完成，暂时无法确认凭据是否保存。服务恢复后请重试。".into()},
                });
                cx.notify();
            });
        }).detach();
    }
    fn connected(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        w.close_dialog(cx);
        if let Some(setup) = &self.setup {
            let _ = setup.update(cx, |s, cx| s.authenticated(cx));
        } else if draft(&self.channel) {
            setup::Setup::open(
                (
                    self.host.clone(),
                    text_value(&self.channel, "channel_type"),
                    Some(self.channel.clone()),
                    setup::Mode::Finalize,
                ),
                w,
                cx,
            );
        }
        let _ = self.host.root.update(cx, |s, cx| s.load(false, cx));
    }
}
fn terminal(status: &str) -> bool {
    matches!(
        status,
        "connected" | "expired" | "denied" | "cancelled" | "error"
    )
}
fn cancel_session(api: Service, session: String, executor: &BackgroundExecutor) {
    executor
        .spawn(async move {
            let _ = api.call::<Value>("cancel_chat_channel_qr", json!({"sessionId":session}));
        })
        .detach();
}
impl Render for Qr {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let failed = terminal(&self.status) && self.status != "connected";
        let visual = if failed {
            Icon::from(IconName::ShieldAlert)
                .size_10()
                .text_color(c.danger())
                .into_any_element()
        } else if self.status == "connected" {
            Icon::from(IconName::CircleCheck)
                .size_10()
                .text_color(rgb(0x10b981))
                .into_any_element()
        } else if matches!(self.status.as_str(), "loading" | "connecting") || self.image.is_none() {
            gpui_kit::component::spinner::Spinner::new()
                .with_size(gpui_kit::component::Size::Large)
                .into_any_element()
        } else {
            img(self.image.as_ref().unwrap().clone())
                .size_full()
                .into_any_element()
        };
        let key = if self.error_code.is_empty() {
            self.status.as_str()
        } else {
            self.error_code.as_str()
        };
        v_flex()
            .items_center()
            .gap_4()
            .py_3()
            .child(
                form::status(
                    &label(&[
                        "qr",
                        "descriptions",
                        self.channel["channel_type"].as_str().unwrap_or_default(),
                    ]),
                    false,
                    cx,
                )
                .text_center(),
            )
            .child(
                h_flex()
                    .size(rems(13.))
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(c.border)
                    .justify_center()
                    .bg(if self.image.is_some() {
                        white()
                    } else {
                        c.muted.opacity(0.3)
                    })
                    .child(visual),
            )
            .child(
                form::status(
                    self.error
                        .as_deref()
                        .unwrap_or(&label(&["qr", "status", key])),
                    failed,
                    cx,
                )
                .text_xs(),
            )
            .when(self.error_code == "verify_code_required", |v| {
                v.child(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .child(
                            Input::new(&self.verify)
                                .bg(cx.theme().input.opacity(0.3))
                                .h_9()
                                .rounded(px(26.)),
                        )
                        .child(
                            Button::new("channel-qr-verify")
                                .primary()
                                .h_8()
                                .px_3()
                                .rounded(px(26.))
                                .label(label(&["qr", "continue"]))
                                .disabled(
                                    self.polling || self.verify.read(cx).value().trim().is_empty(),
                                )
                                .on_click(cx.listener(|s, _, w, cx| s.poll(true, w, cx))),
                        ),
                )
            })
            .when(failed, |v| {
                v.child(
                    Button::new("refresh-channel-qr")
                        .outline()
                        .h_8()
                        .px_3()
                        .rounded(px(26.))
                        .icon(IconName::RefreshCw)
                        .label(label(&["qr", "refresh"]))
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.verify.update(cx, |v, cx| v.set_value("", w, cx));
                            s.start(w, cx);
                        })),
                )
            })
    }
}
