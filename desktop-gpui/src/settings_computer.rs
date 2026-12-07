use super::{form, *};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        menu::{DropdownMenu, PopupMenuItem},
        switch::Switch,
        Disableable, Icon,
    },
};
use serde_json::{json, Value};
#[path = "settings_computer_blocklist.rs"]
mod blocklist;
#[path = "settings_computer_picker.rs"]
mod picker;
#[path = "settings_computer_sharing.rs"]
mod sharing;
#[path = "settings_computer_view.rs"]
mod view;

const FIELDS: [&str; 8] = [
    "grantTtlMinutes",
    "blocklist",
    "blocklistRemoved",
    "allowForeground",
    "defaultDelivery",
    "launchEnabled",
    "clipboardEnabled",
    "screenEnabled",
];
pub(super) struct Computer {
    api: Service,
    settings: Value,
    draft: Value,
    available: Value,
    loading: bool,
    busy: bool,
    error: Option<String>,
    message: String,
    entry: Entity<InputState>,
    duplicate: bool,
    feed: Entity<event_feed::Feed>,
    remote_generation: u64,
    shared: Value,
    share_feed: Entity<event_feed::Feed>,
}
impl Computer {
    pub(super) fn new(api: Service, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let feed = cx.new(|_| event_feed::Feed::default());
        cx.observe(&feed, |s, feed, cx| {
            let value = feed.read(cx).value.clone();
            if value.is_object() {
                s.remote_generation += 1;
                s.apply(value);
                cx.notify();
            }
        })
        .detach();
        let share_feed = cx.new(|_| event_feed::Feed::default());
        cx.on_release(|s: &mut Self, cx| {
            s.feed.update(cx, |feed, _| feed.release());
            s.share_feed.update(cx, |feed, _| feed.release());
        })
        .detach();
        cx.observe(&share_feed, |s, feed, cx| {
            let value = feed.read(cx).value.clone();
            if value.is_object() {
                s.shared = value;
                cx.notify();
            }
        })
        .detach();
        let entry = cx.new(|cx| {
            InputState::new(w, cx).placeholder(label(&["settings", "blocklist", "placeholder"]))
        });
        cx.subscribe_in(&entry, w, |s, _, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::Change) {
                s.duplicate = false;
                cx.notify();
            }
            if matches!(event, InputEvent::PressEnter { .. }) {
                s.add_entry(w, cx);
            }
        })
        .detach();
        let mut s = Self {
            api,
            settings: Value::Null,
            draft: Value::Null,
            available: Value::Null,
            loading: false,
            busy: false,
            error: None,
            message: String::new(),
            entry,
            duplicate: false,
            feed,
            remote_generation: 0,
            shared: Value::Null,
            share_feed,
        };
        s.load(cx);
        s
    }
    fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.busy {
            return;
        }
        self.loading = true;
        self.error = None;
        let (api, feed, generation) = (self.api.clone(), self.feed.clone(), self.remote_generation);
        let sharing = self.share_feed.clone();
        cx.spawn(async move |view, cx| {
            event_feed::Feed::connect(&feed, &api, ("computer-tools-settings://changed", None), cx)
                .await;
            event_feed::Feed::connect(&sharing, &api, ("computer://state", None), cx).await;
            let result = cx
                .background_executor()
                .spawn(async move {
                    let available = api.call::<Value>("computer_available", json!({}));
                    let settings = api.call::<Value>("get_computer_tools_settings", json!({}));
                    let shared = api.call::<Value>("computer_shared_state", json!({}));
                    (available, settings, shared)
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.loading = false;
                match result.0 {
                    Ok(value) => s.available = value,
                    Err(error) => s.error = Some(error),
                }
                match result.1 {
                    Ok(value) => {
                        if s.remote_generation == generation {
                            s.apply(value);
                        }
                    }
                    Err(error) => s.error = Some(error),
                }
                if s.shared.is_null() {
                    if let Ok(value) = result.2 {
                        s.shared = value;
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn apply(&mut self, mut value: Value) {
        for key in ["launchEnabled", "clipboardEnabled", "screenEnabled"] {
            if value[key].is_null() {
                value[key] = false.into();
            }
        }
        if self.settings.is_null() {
            self.draft = value.clone();
        } else {
            for key in FIELDS {
                if self.draft[key] == self.settings[key] {
                    self.draft[key] = value[key].clone();
                }
            }
        }
        self.settings = value;
    }
    fn dirty(&self) -> bool {
        FIELDS
            .iter()
            .any(|key| self.draft[*key] != self.settings[*key])
    }
    fn save(&mut self, enabled: Option<bool>, cx: &mut Context<Self>) {
        if self.busy || self.settings.is_null() {
            return;
        }
        let input = if let Some(enabled) = enabled {
            json!({"enabled":enabled})
        } else {
            let mut changes = serde_json::Map::new();
            for key in FIELDS {
                if self.draft[key] != self.settings[key] {
                    changes.insert(key.into(), self.draft[key].clone());
                }
            }
            Value::Object(changes)
        };
        let command = if enabled.is_some() {
            "set_computer_tools_enabled"
        } else {
            "set_computer_tools_preferences"
        };
        let (api, generation, sent) =
            (self.api.clone(), self.remote_generation, self.draft.clone());
        self.busy = true;
        self.error = None;
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>(command, input) })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(value) => {
                        let latest = if s.remote_generation == generation {
                            value
                        } else {
                            s.settings.clone()
                        };
                        for key in FIELDS {
                            if (enabled.is_none() && s.draft[key] == sent[key])
                                || s.draft[key] == s.settings[key]
                            {
                                s.draft[key] = latest[key].clone();
                            }
                        }
                        s.settings = latest;
                        s.message = label(&["settings", "saved"]);
                    }
                    Err(error) => {
                        eprintln!("保存电脑操作设置失败，command={command}：{error}");
                        s.error = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
fn label(path: &[&str]) -> String {
    if let Some(value)=crate::native_language::label("ComputerUse",path){return value.to_owned();}
    static TEXT: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let mut value = TEXT.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/settings-computer-text.json"))
            .expect("computer settings messages")
    });
    for key in path {
        value = &value[*key];
    }
    value.as_str().unwrap_or_default().into()
}
fn heading(
    (title, hint, icon): (String, String, Option<IconName>),
    control: Option<AnyElement>,
    cx: &App,
) -> Div {
    let c = Colors::get(cx);
    h_flex()
        .items_start()
        .justify_between()
        .gap_3()
        .child(
            v_flex()
                .min_w_0()
                .flex_1()
                .gap_1()
                .child(
                    h_flex()
                        .gap_2()
                        .children(icon.map(|icon| Icon::from(icon).size_4()))
                        .child(
                            div()
                                .text_sm()
                                .line_height(rems(1.25))
                                .font_weight(FontWeight::MEDIUM)
                                .child(title),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .line_height(rems(1.25))
                        .text_color(c.muted_fg)
                        .child(hint),
                ),
        )
        .children(control.map(|control| div().flex_shrink_0().child(control)))
}
fn section(body: Div, cx: &App) -> Div {
    let c = Colors::get(cx);
    v_flex()
        .p_4()
        .gap_3()
        .rounded(rems(0.625))
        .border_1()
        .border_color(c.border)
        .bg(c.panel)
        .child(body)
}
fn card(body: Div, cx: &App) -> Div {
    let c = Colors::get(cx);
    v_flex()
        .rounded(rems(0.625))
        .border_1()
        .border_color(c.border)
        .bg(c.muted.opacity(0.3))
        .child(body)
}
