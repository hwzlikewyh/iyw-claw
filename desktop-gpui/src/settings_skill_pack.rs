use super::{form, *};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        switch::Switch,
        Disableable, Sizable, WindowExt,
    },
};
use serde_json::{json, Value};

#[path = "settings_skill_catalog.rs"]
mod catalog;
#[path="settings_skill_detail.rs"] mod detail;
use detail::Detail;
#[path = "settings_internet_config.rs"]
mod internet_config;
#[path="settings_internet_channels.rs"] mod internet_channels;
#[path = "settings_skill_tools.rs"]
mod tool_view;
#[path = "settings_skill_pack_view.rs"]
mod view;
use view::label;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Family {
    Office,
    Internet,
}
impl Family {
    fn key(self) -> &'static str {
        match self {
            Self::Office => "office_tools",
            Self::Internet => "internet_tools",
        }
    }
    fn list(self) -> &'static str {
        match self {
            Self::Office => "officecli_list_skills",
            Self::Internet => "internet_tools_list_skills",
        }
    }
    fn detect(self) -> &'static str {
        match self {
            Self::Office => "officecli_detect",
            Self::Internet => "internet_tools_detect",
        }
    }
    fn sync(self) -> &'static str {
        match self {
            Self::Office => "officecli_sync_skills",
            Self::Internet => "internet_tools_sync_skills",
        }
    }
}
pub(super) struct SkillPack {
    api: Service,
    family: Family,
    tools: Vec<Value>,
    skills: Vec<Value>,
    state: Value,
    search: Entity<InputState>,
    busy: bool,
    loaded: bool,
    message: String,
    failed: bool,
    channels: Vec<Value>,
    doctor: String,
    detail: Option<Entity<Detail>>,
    feed: Entity<event_feed::Feed>,
}
impl SkillPack {
    pub(super) fn new(
        api: Service,
        family: Family,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            InputState::new(w, cx).placeholder(if family == Family::Office {
                label(&["OfficeToolsSettings", "searchPlaceholder"])
            } else {
                label(&["InternetToolsSettings", "searchSkills"])
            })
        });
        cx.subscribe(&search, |_, _, e, cx| {
            if matches!(e, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        let feed = cx.new(|_| event_feed::Feed::default());
        cx.on_release(|s: &mut Self, cx| s.feed.update(cx, |feed, _| feed.release()))
            .detach();
        cx.observe(&feed, |_, _, cx| cx.notify()).detach();
        let mut s = Self {
            api,
            family,
            tools: if family == Family::Office {
                vec![Value::Null]
            } else {
                vec![json!({"id":"agent_reach"}), json!({"id":"opencli"})]
            },
            skills: vec![],
            state: Value::Null,
            search,
            busy: false,
            loaded: false,
            message: String::new(),
            failed: false,
            channels: vec![],
            doctor: String::new(),
            detail: None,
            feed,
        };
        s.load(cx);
        s
    }
    fn load(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        let (api, family) = (self.api.clone(), self.family);
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { snapshot(&api, family) })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(data) => {
                        s.apply(data);
                        s.message.clear();
                        s.failed = false;
                    }
                    Err(error) => s.error("load", error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn apply(&mut self, (tools, skills, state): (Vec<Value>, Vec<Value>, Value)) {
        self.tools = tools;
        self.skills = skills;
        self.state = state;
        self.loaded = true;
    }
    fn error(&mut self, command: &str, error: String) {
        eprintln!("技能设置操作失败，command={command}：{error}");
        self.message = error;
        self.failed = true;
    }
    fn run(&mut self, (command, input): (&'static str, Value), cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.failed = false;
        self.message = "正在处理…".into();
        let (api, family) = (self.api.clone(), self.family);
        let feed = self.feed.clone();
        cx.spawn(async move |view, cx| {
            if command == "officecli_install" {
                event_feed::Feed::connect(
                    &feed,
                    &api,
                    (
                        "app://officecli-install",
                        input["taskId"].as_str().map(str::to_owned),
                    ),
                    cx,
                )
                .await;
            }
            let (result, refreshed) = cx
                .background_executor()
                .spawn(async move {
                    let result = operate(&api, family, command, input);
                    let refreshed = snapshot(&api, family);
                    (result, refreshed)
                })
                .await;
            let _ = feed.update(cx, |s, cx| s.stop(cx));
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                if let Ok(data) = refreshed.as_ref() {
                    s.apply(data.clone());
                }
                match result {
                    Ok(value) => {
                        if command == "internet_tools_agent_reach_doctor" {
                            s.channels = value.as_array().cloned().unwrap_or_default();
                        }
                        if command == "internet_tools_opencli_doctor" {
                            s.doctor = string(&value, "message").into();
                        }
                        let errors = report_errors(&value);
                        s.failed = !errors.is_empty();
                        s.message = if errors.is_empty() {
                            "已完成".into()
                        } else {
                            format!("部分操作未完成：{errors}")
                        };
                        if let Err(error) = refreshed {
                            s.error("refresh", format!("操作完成，但状态刷新失败：{error}"));
                        }
                    }
                    Err(error) => s.error(command, error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
type Snapshot = (Vec<Value>, Vec<Value>, Value);
fn snapshot(api: &Service, family: Family) -> Result<Snapshot, String> {
    let detected: Value = api.call(family.detect(), json!({}))?;
    let tools = if family == Family::Office {
        vec![detected]
    } else {
        detected.as_array().cloned().unwrap_or_default()
    };
    let skills = api.call(family.list(), json!({}))?;
    let state = api.call(
        "managed_skills_get_family_state",
        json!({"family":family.key()}),
    )?;
    Ok((tools, skills, state))
}
fn operate(
    api: &Service,
    family: Family,
    command: &'static str,
    input: Value,
) -> Result<Value, String> {
    let mut result: Value = api.call(command, input)?;
    if command == "officecli_install" {
        result = api.call(family.sync(), json!({}))?;
    }
    if matches!(
        command,
        "internet_tool_install" | "internet_tools_sync_skills"
    ) {
        let reconciled: Value = api.call(
            "managed_skills_reconcile_family",
            json!({"family":family.key()}),
        )?;
        let errors = report_errors(&reconciled);
        if !errors.is_empty() {
            return Err(format!("工具已处理，但技能同步未完成：{errors}"));
        }
    }
    Ok(result)
}
fn string<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}
fn report_errors(value: &Value) -> String {
    let mut errors: Vec<_> = value["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    errors.extend(
        value["results"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["ok"] == false)
            .map(|r| string(r, "error").to_owned()),
    );
    errors.join("\n")
}
