use super::{form, *};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        menu::{DropdownMenu, PopupMenuItem},
        switch::Switch,
        Disableable, Icon, WindowExt,
    },
};
use serde_json::{json, Value};
#[path = "settings_channel_connected.rs"]
mod connected;
#[path = "settings_channel_market.rs"]
mod market;
#[path = "settings_channel_notifications.rs"]
mod notifications;
#[path = "settings_channel_qr.rs"]
mod qr;
#[path = "settings_channel_runtime.rs"]
mod runtime;
#[path = "settings_channel_setup.rs"]
mod setup;
#[path = "settings_channels_view.rs"]
mod view;
#[path = "settings_channel_wecom.rs"]
mod wecom;

#[derive(Clone)]
struct Host {
    api: Service,
    root: WeakEntity<Channels>,
    workspace: WeakEntity<Workspace>,
    main: AnyWindowHandle,
}
pub(super) struct Channels {
    api: Service,
    workspace: WeakEntity<Workspace>,
    main: AnyWindowHandle,
    channels: Vec<Value>,
    statuses: Vec<Value>,
    readiness: Vec<Value>,
    loading: bool,
    error: Option<String>,
    busy: std::collections::HashSet<i64>,
    selected: &'static str,
    query: Entity<InputState>,
    mode: &'static str,
    runtime: Option<Entity<runtime::Runtime>>,
    notifications: std::collections::HashMap<i64, Entity<notifications::Notifications>>,
    feed: Entity<event_feed::Feed>,
    revision: u64,
    generation: u64,
}
impl Channels {
    pub(super) fn new(
        (api, workspace, main): (Service, WeakEntity<Workspace>, AnyWindowHandle),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new(w, cx).placeholder(label(&["market", "search"])));
        cx.subscribe(&query, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        let feed = cx.new(|_| event_feed::Feed::default());
        cx.observe(&feed, |s, feed, cx| {
            let payload = feed.read(cx).value.clone();
            if let Some(id) = payload["channel_id"].as_i64() {
                s.revision += 1;
                s.statuses.retain(|status| status["channel_id"] != id);
                s.statuses.push(payload);
                cx.notify();
            }
        })
        .detach();
        cx.on_release(|s: &mut Self, cx| s.feed.update(cx, |feed, _| feed.release()))
            .detach();
        let mut s = Self {
            api,
            workspace,
            main,
            channels: vec![],
            statuses: vec![],
            readiness: vec![],
            loading: true,
            error: None,
            busy: Default::default(),
            selected: "connected",
            query,
            mode: "all",
            runtime: None,
            notifications: Default::default(),
            feed,
            revision: 0,
            generation: 0,
        };
        s.load(true, cx);
        s
    }
    fn host(&self, cx: &Context<Self>) -> Host {
        Host {
            api: self.api.clone(),
            root: cx.weak_entity(),
            workspace: self.workspace.clone(),
            main: self.main,
        }
    }
    fn load(&mut self, subscribe: bool, cx: &mut Context<Self>) {
        self.generation += 1;
        let (api, feed, generation, revision) = (
            self.api.clone(),
            self.feed.clone(),
            self.generation,
            self.revision,
        );
        cx.spawn(async move |view, cx| {
            if subscribe {
                event_feed::Feed::connect(&feed, &api, ("chat-channel://status", None), cx).await;
            }
            let rows = api.read_async::<Vec<Value>>(
                cx.background_executor(),
                "list_chat_channels",
                json!({}),
            );
            let status = api.read_async::<Vec<Value>>(
                cx.background_executor(),
                "get_chat_channel_status",
                json!({}),
            );
            let readiness = api.read_async::<Vec<Value>>(
                cx.background_executor(),
                "get_chat_channel_readiness",
                json!({}),
            );
            let (rows, status, readiness) = (
                rows.await,
                status.await.unwrap_or_default(),
                readiness.await.unwrap_or_default(),
            );
            let _ = view.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                s.loading = false;
                match rows {
                    Ok(rows) => {
                        s.channels = rows;
                        s.readiness = readiness;
                        if s.revision == revision {
                            s.statuses = status;
                        }
                        s.error = None;
                        s.load_notifications(cx);
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn load_notifications(&mut self, cx: &mut Context<Self>) {
        let ids: std::collections::HashSet<_> = self
            .channels
            .iter()
            .filter(|row| !draft(row))
            .filter_map(|row| row["id"].as_i64())
            .collect();
        self.notifications.retain(|id, _| ids.contains(id));
        for id in ids {
            let api = self.api.clone();
            self.notifications
                .entry(id)
                .or_insert_with(|| cx.new(|cx| notifications::Notifications::new(api, id, cx)));
        }
    }
    fn select(
        &mut self,
        view: &'static str,
        channel: Option<i64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected == view && channel.is_none() {
            return;
        }
        if self.selected == "market" {
            self.mode = "all";
            self.query.update(cx,|q,cx|q.set_value("",w,cx));
        }
        self.selected = view;
        if view == "runtime" {
            let host = self.host(cx);
            let channels = self
                .channels
                .iter()
                .filter(|row| !draft(row))
                .cloned()
                .collect();
            self.runtime = Some(cx.new(|cx| runtime::Runtime::new(host, channels, channel, w, cx)));
        } else {
            self.runtime = None;
        }
        cx.notify();
    }
    fn run(
        &mut self,
        channel: Value,
        (command, input): (&'static str, Value),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = channel["id"].as_i64() else {
            return;
        };
        if !self.busy.insert(id) {
            return;
        }
        self.error = None;
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let result = api.call::<Value>(command, input)?;
                    if matches!(
                        command,
                        "quick_check_chat_channel" | "full_loop_chat_channel"
                    ) {
                        if result["roundtrip"].is_object()
                            && result["roundtrip"]["verified"] != true
                        {
                            return Err(result["roundtrip"]["details"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join("; "));
                        }
                        if let Some(stage) = result["readiness"]["stages"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .find(|v| v["ok"] != true)
                        {
                            return Err(stage["error"]
                                .as_str()
                                .or_else(|| stage["key"].as_str())
                                .unwrap_or("诊断失败")
                                .into());
                        }
                    }
                    Ok(())
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.busy.remove(&id);
                match result {
                    Ok(()) => s.load(false, cx),
                    Err(error) => {
                        if channel["channel_type"] == "weixin" {
                            s.authorize(channel, w, cx);
                        } else {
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
    fn open_setup(
        &mut self,
        kind: String,
        row: Option<Value>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match kind.as_str() {
            "weixin" => self.start_weixin(row, w, cx),
            "wecom_agent" => wecom::Wizard::open((self.host(cx), row), w, cx),
            _ => setup::Setup::open((self.host(cx), kind, row, setup::Mode::Authenticate), w, cx),
        }
    }
    fn authorize(&self, channel: Value, w: &mut Window, cx: &mut Context<Self>) {
        qr::Qr::open((self.host(cx), channel, None, None), w, cx);
    }
    fn start_weixin(&mut self, row: Option<Value>, w: &mut Window, cx: &mut Context<Self>) {
        let api = self.api.clone();
        cx.spawn_in(w,async move|view,cx|{
            let result=cx.background_executor().spawn(async move{
                let channel=match row{Some(row)=>row,None=>api.call::<Value>("create_chat_channel",json!({"name":label(&["market","draftNames","weixin"]),"channelType":"weixin","configJson":json!({"base_url":"https://ilinkai.weixin.qq.com","setup_state":"pending_auth"}).to_string(),"enabled":false,"dailyReportEnabled":false}))?};
                let token=api.call::<bool>("get_chat_channel_has_token",json!({"channelId":channel["id"]}))?;
                let ready=token && api.call::<Value>("test_chat_channel",json!({"id":channel["id"]})).is_ok();Ok::<_,String>((channel,ready))
            }).await;
            let _=view.update_in(cx,|s,w,cx|{match result{Ok((channel,ready))=>{
                if ready{setup::Setup::open((s.host(cx),"weixin".into(),Some(channel),setup::Mode::Finalize),w,cx);}
                else{qr::Qr::open((s.host(cx),channel,None,None),w,cx);}s.load(false,cx);
            },Err(error)=>s.error=Some(error)}cx.notify();});
        }).detach();
    }
}
fn label(path: &[&str]) -> String {
    if let Some(value)=crate::native_language::label("ChatChannelSettings",path){return value.to_owned();}
    static TEXT: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let mut value = TEXT.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/settings-channels-text.json"))
            .expect("channel messages")
    });
    for key in path {
        value = &value[*key];
    }
    value.as_str().unwrap_or_default().into()
}
fn config(row: &Value) -> Value {
    row["config_json"]
        .as_str()
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}
fn draft(row: &Value) -> bool {
    config(row)["setup_state"]
        .as_str()
        .is_some_and(|s| s != "ready")
}
fn text_value(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}
fn type_label(kind: &str) -> String {
    label(&[match kind {
        "wecom_ai_bot" => "wecomAiBot",
        "wecom_agent" => "wecomAgent",
        other => other,
    }])
}
