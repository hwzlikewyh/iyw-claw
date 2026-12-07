use super::*;
#[path = "settings_channel_setup_actions.rs"]
mod actions;
#[path = "settings_channel_fields.rs"]
mod fields;
#[path = "settings_channel_setup_view.rs"]
mod view;
#[path="settings_channel_legacy_auth.rs"]mod legacy;
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mode {
    Authenticate,
    Finalize,
    Edit,
}
pub(super) struct Setup {
    host: Host,
    kind: String,
    working: Option<Value>,
    mode: Mode,
    fields: std::collections::HashMap<&'static str, Entity<InputState>>,
    agents: Vec<Value>,
    agent: Option<String>,
    region: &'static str,
    has_token: bool,
    daily: bool,
    group: bool,
    busy: bool,
    error: Option<String>,
    legacy:Option<Entity<legacy::LegacyAuth>>,
}
impl Setup {
    pub(super) fn open(
        (host, kind, working, mode): (Host, String, Option<Value>, Mode),
        w: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| Self::new((host, kind, working, mode), w, cx));
        let owner = view.downgrade();
        w.open_dialog(cx, move |dialog, w, cx| {
            let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
            let state = view.read(cx);
            let title = match state.mode {
                Mode::Edit => label(&["editChannel"]),
                Mode::Finalize => label(&["market", "finishSetup"]),
                Mode::Authenticate => label(&["market", "configureTitle"])
                    .replace("{channel}", &type_label(&state.kind)),
            };
            let owner = owner.clone();
            dialog
                .title(title)
                .w(
                    (w.viewport_size().width - px(32.)).min(px(if state.mode == Mode::Edit {
                        448.
                    } else {
                        672.
                    })),
                )
                .child(view.clone())
                .on_close(move |_, _, cx| {
                    if let Some(view) = owner.upgrade() {
                        let root = view.read(cx).host.root.clone();
                        let _ = root.update(cx, |s, cx| s.load(false, cx));
                    }
                })
        });
    }
    pub(super) fn new(
        (host, kind, working, mode): (Host, String, Option<Value>, Mode),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let row = working.as_ref().unwrap_or(&Value::Null);
        let cfg = config(row);
        let values = [
            (
                "name",
                row["name"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| label(&["market", "draftNames", &kind])),
            ),
            ("token", String::new()),
            ("app_id", text_value(&cfg, "app_id")),
            ("bot_id", text_value(&cfg, "bot_id")),
            ("client_id", text_value(&cfg, "client_id")),
            (
                "chat_id",
                cfg["chat_id"]
                    .as_str()
                    .or_else(|| cfg["default_chatid"].as_str())
                    .unwrap_or_default()
                    .into(),
            ),
            ("base_url", text_value(&cfg, "base_url")),
            (
                "time",
                row["daily_report_time"].as_str().unwrap_or("18:00").into(),
            ),
            ("user_id", text_value(&cfg, "default_user_id")),
        ];
        let fields = values
            .into_iter()
            .map(|(key, value)| {
                let input = cx.new(|cx| {
                    InputState::new(w, cx)
                        .default_value(value)
                        .masked(key == "token")
                });
                cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                })
                .detach();
                (key, input)
            })
            .collect();
        let region = if cfg["lark_region"] == "lark" {
            "lark"
        } else {
            "feishu"
        };
        let agent = if mode == Mode::Authenticate {
            None
        } else {
            cfg["default_agent_type"].as_str().map(str::to_owned)
        };
        let daily =
            (mode == Mode::Edit || kind == "wecom_agent") && row["daily_report_enabled"] == true;
        let group = cfg["group_auto_reply_enabled"].as_bool().unwrap_or(true);
        let legacy=(kind=="wecom").then(||cx.new(|cx|legacy::LegacyAuth::new(host.api.clone(),cx)));
        let s = Self {
            host,
            kind,
            working,
            mode,
            fields,
            agents: vec![],
            agent,
            region,
            has_token: false,
            daily,
            group,
            busy: false,
            error: None,
            legacy,
        };
        let (api, id) = (
            s.host.api.clone(),
            s.working.as_ref().map(|row| row["id"].clone()),
        );
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let agents = api
                        .call::<Vec<Value>>("acp_list_agents", json!({}))
                        .unwrap_or_default();
                    let token = id
                        .and_then(|id| {
                            api.call::<bool>("get_chat_channel_has_token", json!({"channelId":id}))
                                .ok()
                        })
                        .unwrap_or(false);
                    (agents, token)
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.agents = result
                    .0
                    .into_iter()
                    .filter(|v| {
                        v["enabled"] == true
                            && v["installed_version"]
                                .as_str()
                                .is_some_and(|v| !v.is_empty())
                    })
                    .collect();
                s.has_token = result.1;
                s.fields["token"].update(cx, |field, cx| {
                    field.set_placeholder(
                        label(&[if result.1 {
                            "tokenPlaceholderKeep"
                        } else {
                            "secretRequired"
                        }]),
                        w,
                        cx,
                    )
                });
                cx.notify();
            });
        })
        .detach();
        s
    }
    fn value(&self, key: &str, cx: &App) -> String {
        self.fields
            .get(key)
            .map(|input| input.read(cx).value().trim().to_owned())
            .unwrap_or_default()
    }
    fn values(&self, cx: &App) -> Value {
        Value::Object(
            self.fields
                .keys()
                .map(|key| ((*key).to_owned(), json!(self.value(key, cx))))
                .collect(),
        )
    }
    pub(super) fn authenticated(&mut self, cx: &mut Context<Self>) {
        self.mode = Mode::Finalize;
        self.error = None;
        cx.notify();
    }
    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.mode == Mode::Authenticate {
            self.authenticate(false, w, cx);
        } else {
            self.save(w, cx);
        }
    }
}
