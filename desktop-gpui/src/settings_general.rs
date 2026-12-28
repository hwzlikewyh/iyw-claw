use super::{form, preferences::Preferences, *};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    switch::Switch,
    Disableable, Sizable,
};
use serde_json::{json, Value};
#[path = "settings_delegation_defaults.rs"]
mod defaults;
#[path = "settings_delegation_view.rs"]
mod delegation_view;
#[path = "settings_browser.rs"]
mod browser;
#[path = "settings_general_update.rs"]
mod update;
#[path = "settings_general_view.rs"]
mod view;
#[path = "settings_question_preference.rs"]
mod question_preference;

pub(super) struct General {
    api: Service,
    owner: WeakEntity<Workspace>,
    tab_limit: Entity<InputState>,
    depth: Entity<InputState>,
    cache: Entity<InputState>,
    engine: browser::Engine,
    auto_update: bool,
    update: update::Setting,
    delegation: Value,
    agents: Vec<crate::service::Agent>,
    selected_agent: String,
    controls: crate::selector_state::Controls,
    defaults_tab: bool,
    loading: bool,
    saving: bool,
    message: String,
    failed: bool,
    question_settings: Entity<question_preference::QuestionSettings>,
}
impl General {
    pub(super) fn new(
        api: Service,
        owner: WeakEntity<Workspace>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tab_limit = cx.new(|cx| InputState::new(w, cx));
        tab_limit.update(cx, |s, cx| {
            s.set_value(Preferences::current(cx).tab_limit.to_string(), w, cx)
        });
        cx.subscribe_in(&tab_limit, w, |s, _, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                s.save_tab_limit(w, cx);
            }
        })
        .detach();
        let question_settings =
            cx.new(|_| question_preference::QuestionSettings::new(api.clone()));
        let mut page = Self {
            api,
            owner,
            question_settings,
            tab_limit,
            depth: cx.new(|cx| InputState::new(w, cx)),
            cache: cx.new(|cx| InputState::new(w, cx)),
            engine: Default::default(),
            auto_update: true,
            update: Default::default(),
            delegation: Value::Null,
            agents: vec![],
            selected_agent: String::new(),
            controls: Default::default(),
            defaults_tab: false,
            loading: false,
            saving: false,
            message: String::new(),
            failed: false,
        };
        page.load(w, cx);
        page.check_engine(cx);
        page.update_preference(None,cx);
        page
    }
    fn load(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        self.loading = true;
        let api = self.api.clone();
        cx.spawn_in(w, async move |page, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let skills = api.call::<Value>("get_skill_auto_update_settings", json!({}))?;
                    let delegation = api.call::<Value>("get_delegation_settings", json!({}))?;
                    let agents = api
                        .call::<Vec<Value>>("acp_list_agents", json!({}))?
                        .into_iter()
                        .filter(|a| {
                            a["enabled"] == true
                                && a["installed_version"]
                                    .as_str()
                                    .is_some_and(|v| !v.is_empty())
                        })
                        .map(serde_json::from_value::<crate::service::Agent>)
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|e| e.to_string())?;
                    Ok::<_, String>((skills, delegation, agents))
                })
                .await;
            let _ = page.update_in(cx, |s, w, cx| {
                s.loading = false;
                match result {
                    Ok((skills, delegation, agents)) => {
                        s.auto_update = skills["enabled"] == true;
                        s.apply_delegation(delegation, w, cx);
                        s.agents = agents.into_iter().filter(|a| a.enabled).collect();
                        if !s.agents.iter().any(|a| a.agent_type == s.selected_agent) {
                            s.selected_agent = s
                                .agents
                                .first()
                                .map(|a| a.agent_type.clone())
                                .unwrap_or_default();
                        }
                        s.feedback(Ok(()));
                        if s.defaults_tab {
                            s.load_default_models(cx);
                        }
                    }
                    Err(error) => s.feedback(Err(error)),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn apply_delegation(&mut self, value: Value, w: &mut Window, cx: &mut Context<Self>) {
        self.depth.update(cx, |s, cx| {
            s.set_value(
                value["depth_limit"].as_u64().unwrap_or(1).to_string(),
                w,
                cx,
            )
        });
        self.cache.update(cx, |s, cx| {
            s.set_value(
                value["completed_cache_max_mb"]
                    .as_u64()
                    .unwrap_or(512)
                    .to_string(),
                w,
                cx,
            )
        });
        self.delegation = value;
    }
    fn feedback(&mut self, result: Result<(), String>) {
        self.failed = result.is_err();
        self.message = result.err().unwrap_or_default();
    }
    fn locked(&self) -> bool {
        self.delegation["effective"]["kill_switch_active"] == true
    }
    fn save_remote(&mut self, skill: Option<bool>, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        let mut value = self.delegation.clone();
        if skill.is_none() {
            let depth = self
                .depth
                .read(cx)
                .value()
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .unwrap_or(1.)
                .trunc()
                .clamp(1., 8.) as u64;
            let cache = self
                .cache
                .read(cx)
                .value()
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .unwrap_or(512.)
                .trunc()
                .max(0.) as u64;
            value["depth_limit"] = depth.into();
            value["completed_cache_max_mb"] = cache.into();
        }
        let command = if skill.is_some() {
            "update_skill_auto_update_settings"
        } else {
            "set_delegation_settings"
        };
        let value = skill.map_or(value, |enabled| json!({"enabled":enabled}));
        self.saving = true;
        let api = self.api.clone();
        cx.spawn_in(w, async move |page, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>(command, json!({"settings":value})) })
                .await;
            let _ = page.update_in(cx, |s, w, cx| {
                s.saving = false;
                match result {
                    Ok(value) => {
                        if skill.is_some() {
                            s.auto_update = value["enabled"] == true;
                        } else {
                            s.apply_delegation(value, w, cx);
                        }
                        s.feedback(Ok(()));
                        s.message = "已保存".into();
                    }
                    Err(error) => {
                        eprintln!("保存常规设置失败，command={command}：{error}");
                        s.feedback(Err(error));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn save_tab_limit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let mut prefs = Preferences::current(cx);
        const MAX_SAFE_INTEGER:f64=9_007_199_254_740_991.;
        let value=self.tab_limit.read(cx).value();
        let parsed=value.trim().parse::<f64>().ok().filter(|n|n.is_finite() && *n>=0. && n.fract()==0. && *n<=MAX_SAFE_INTEGER);
        let Some(limit)=parsed.map(|n|n as usize)else{
            self.feedback(Err("请输入大于或等于 0 的整数。".into()));
            self.tab_limit.update(cx,|input,cx|input.set_value(prefs.tab_limit.to_string(),w,cx));
            cx.notify();return;
        };
        prefs.tab_limit = limit;
        if limit == Preferences::current(cx).tab_limit {
            return;
        }
        self.feedback(prefs.save(cx));
        if !self.failed {
            self.tab_limit
                .update(cx, |s, cx| s.set_value(limit.to_string(), w, cx));
        }
        cx.notify();
    }
}
