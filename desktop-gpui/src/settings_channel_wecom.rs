use super::*;
use gpui_kit::component::checkbox::Checkbox;
#[path = "settings_wecom_actions.rs"]
mod actions;
#[path = "settings_wecom_secrets.rs"]
mod secrets;
#[path = "settings_wecom_view.rs"]
mod view;
#[derive(Clone)]
struct Secrets {
    path: String,
    token: String,
    aes: String,
}
pub(super) struct Wizard {
    host: Host,
    working: Option<Value>,
    step: u8,
    web_running: bool,
    confirmed: bool,
    fields: std::collections::HashMap<&'static str, Entity<InputState>>,
    secrets: Secrets,
    secrets_available: bool,
    verified: bool,
    busy: bool,
    error: Option<String>,
    poll: Option<Task<()>>,
    finish: Option<Entity<setup::Setup>>,
    visible: std::collections::HashSet<&'static str>,
    copied: Option<&'static str>,
}
impl Wizard {
    pub(super) fn open((host, working): (Host, Option<Value>), w: &mut Window, cx: &mut App) {
        let view = cx.new(|cx| Self::new((host, working), w, cx));
        w.open_dialog(cx, move |dialog, w, _| {
            let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
            dialog
                .title(label(&["market", "wecomAgent", "title"]))
                .w((w.viewport_size().width - px(32.)).min(px(896.)))
                .child(view.clone())
        });
    }
    fn new((host, working): (Host, Option<Value>), w: &mut Window, cx: &mut Context<Self>) -> Self {
        let cfg = working.as_ref().map(config).unwrap_or_else(|| json!({}));
        let resumed = cfg["setup_state"] == "pending_callback";
        let verified = cfg["callback_verified_at"]
            .as_str()
            .is_some_and(|s| !s.is_empty());
        let fields = [
            ("url", text_value(&cfg, "external_base_url")),
            ("corp", text_value(&cfg, "corp_id")),
            ("agent", text_value(&cfg, "agent_id")),
            ("secret", String::new()),
        ]
        .into_iter()
        .map(|(key, value)| {
            let field = cx.new(|cx| {
                InputState::new(w, cx)
                    .default_value(value)
                    .masked(key == "secret")
            });
            cx.subscribe(&field, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
            .detach();
            (key, field)
        })
        .collect();
        let result = secrets::generate();
        let error = result.as_ref().err().cloned();
        let mut secrets = result.unwrap_or_else(|_| Secrets {
            path: String::new(),
            token: String::new(),
            aes: String::new(),
        });
        if let Some(path) = cfg["callback_path"].as_str().filter(|s| !s.is_empty()) {
            secrets.path = path.into();
        }
        let mut s = Self {
            host,
            working,
            step: if verified {
                4
            } else if resumed {
                3
            } else {
                1
            },
            web_running: false,
            confirmed: false,
            fields,
            secrets,
            secrets_available: !resumed,
            verified,
            busy: false,
            error,
            poll: None,
            finish: None,
            visible: Default::default(),
            copied: None,
        };
        let api = s.host.api.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>("get_web_server_status", json!({})) })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.web_running = result.is_ok_and(|v| !v.is_null());
                cx.notify();
            });
        })
        .detach();
        s.sync_step(w, cx);
        s
    }
    fn value(&self, key: &str, cx: &App) -> String {
        self.fields[key].read(cx).value().trim().to_owned()
    }
    fn url(&self, cx: &App) -> Option<String> {
        normalize_url(&self.value("url", cx))
    }
    fn sync_step(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.step != 3 {
            self.poll = None;
        }
        if self.step == 3 && !self.verified && self.poll.is_none() {
            self.watch(cx);
        }
        if self.step == 4 && self.finish.is_none() {
            let (host, row) = (self.host.clone(), self.working.clone());
            self.finish = Some(cx.new(|cx| {
                setup::Setup::new(
                    (host, "wecom_agent".into(), row, setup::Mode::Finalize),
                    w,
                    cx,
                )
            }));
        }
    }
    fn next(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        match self.step {
            1 => {
                if self.confirmed && self.url(cx).is_some() {
                    self.step = 2;
                }
            }
            2 => self.save(false, w, cx),
            3 => {
                if self.verified {
                    self.step = 4;
                }
            }
            _ => {}
        }
        self.sync_step(w, cx);
        cx.notify();
    }
    fn watch(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.working.as_ref().and_then(|v| v["id"].as_i64()) else {
            return;
        };
        let api = self.host.api.clone();
        self.poll = Some(cx.spawn(async move |view, cx| loop {
            let client = api.clone();
            let result = cx
                .background_executor()
                .spawn(async move { client.call::<Vec<Value>>("list_chat_channels", json!({})) })
                .await;
            let again = view
                .update(cx, |s, cx| {
                    if s.step != 3 {
                        return false;
                    }
                    match result {
                        Ok(rows) => {
                            if let Some(row) = rows.into_iter().find(|v| v["id"] == id) {
                                if config(&row)["callback_verified_at"]
                                    .as_str()
                                    .is_some_and(|s| !s.is_empty())
                                {
                                    s.verified = true;
                                    s.working = Some(row);
                                    s.error = None;
                                    cx.notify();
                                    return false;
                                }
                            }
                        }
                        Err(_) => {
                            s.error = Some(label(&["market", "wecomAgent", "callbackPollFailed"]));
                            cx.notify();
                        }
                    }
                    true
                })
                .unwrap_or(false);
            if !again {
                break;
            }
            cx.background_executor().timer(Duration::from_secs(2)).await;
        }));
    }
}
fn normalize_url(value: &str) -> Option<String> {
    let url = url::Url::parse(value.trim()).ok()?;
    (url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none())
    .then(|| url.as_str().trim_end_matches('/').to_owned())
}
