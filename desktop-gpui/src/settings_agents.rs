use super::{form, *};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        switch::Switch,
        Disableable,
    },
};
use serde_json::{json, Value};
#[path = "settings_agents_actions.rs"]
mod actions;
#[path = "settings_agent_install.rs"] mod install;
#[path = "settings_agent_cards.rs"]
mod cards;
#[path = "settings_agent_overview.rs"]
mod overview;
#[path = "settings_agent_version_actions.rs"]
mod version_actions;
#[path = "settings_agent_versions.rs"]
mod versions;
#[path = "settings_agents_view.rs"]
mod view;
use cards::agent_icon;
#[path = "settings_agent_labels.rs"]
mod labels;
use labels::{label, profile, version_state};

pub(super) struct Agents {
    api: Service,
    owner: WeakEntity<Workspace>,
    agents: Vec<Value>,
    selected: String,
    concurrency: Entity<InputState>,
    concurrency_settings: Value,
    snapshot: Value,
    history: Vec<Value>,
    checks: Value,
    version: String,
    generation: u64,
    loading: bool,
    loading_version: bool,
    busy: bool,
    message: String,
    error: Option<String>,
    version_error: Option<String>,
    install_feed: Entity<event_feed::Feed>,
}
impl Agents {
    pub(super) fn new(
        api: Service,
        owner: WeakEntity<Workspace>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let install_feed = cx.new(|_| event_feed::Feed::default());
        cx.observe(&install_feed, |_,_,cx| cx.notify()).detach();
        cx.on_release(|s: &mut Self,cx| s.install_feed.update(cx,|feed,_|feed.release())).detach();
        let mut page = Self {
            install_feed,
            api,
            owner,
            agents: vec![],
            selected: String::new(),
            concurrency: cx.new(|cx| InputState::new(w, cx)),
            concurrency_settings: Value::Null,
            snapshot: Value::Null,
            history: vec![],
            checks: Value::Null,
            version: String::new(),
            generation: 0,
            loading: false,
            loading_version: false,
            busy: false,
            message: String::new(),
            error: None,
            version_error: None,
        };
        page.load(w, cx);
        page
    }
    fn load(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.busy {
            return;
        }
        self.loading = true;
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let agents = api.call::<Vec<Value>>("acp_list_agents", json!({}))?;
                    let limit = api.call::<Value>("get_agent_concurrency_settings", json!({}));
                    Ok::<_, String>((agents, limit))
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.loading = false;
                match result {
                    Ok((agents, limit)) => {
                        s.agents = agents;
                        s.agents
                            .sort_by_key(|a| a["sort_order"].as_i64().unwrap_or_default());
                        if !s.agents.iter().any(|a| key(a) == s.selected) || s.selected == "codex" {
                            s.selected = s
                                .agents
                                .iter()
                                .find(|a| key(a) != "codex")
                                .map(|a| key(a).to_owned())
                                .unwrap_or_default();
                        }
                        match limit {
                            Ok(limit) => {
                                if s.concurrency_settings.is_null() {
                                    s.concurrency.update(cx, |input, cx| {
                                        input.set_value(
                                            limit["max_concurrent_subagents"]
                                                .as_u64()
                                                .unwrap_or(40)
                                                .to_string(),
                                            w,
                                            cx,
                                        )
                                    });
                                }
                                s.concurrency_settings = limit;
                                s.error = None;
                            }
                            Err(error) => s.error = Some(error),
                        }
                        s.load_versions(false, cx);
                        s.probe_runtime(cx);
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn agent(&self) -> Option<&Value> {
        self.agents.iter().find(|a| key(a) == self.selected)
    }
    fn inventory(&self) -> &Value {
        self.snapshot["agents"]
            .as_array()
            .and_then(|items| items.iter().find(|a| a["agentType"] == self.selected))
            .unwrap_or(&Value::Null)
    }
    fn platform(&self) -> &Value {
        self.snapshot["catalog"]["snapshot"]["platforms"]
            .as_array()
            .and_then(|items| {
                items
                    .iter()
                    .find(|a| a["registryId"] == self.inventory()["registryId"])
            })
            .unwrap_or(&Value::Null)
    }
    fn select(&mut self, agent: &str, cx: &mut Context<Self>) {
        if self.busy || self.selected == agent {
            return;
        }
        self.selected = agent.to_owned();
        self.error = None;
        self.message.clear();
        self.version.clear();
        self.checks = Value::Null;
        self.load_versions(false, cx);
        self.probe_runtime(cx);
        cx.notify();
    }
}
fn key(value: &Value) -> &str {
    value["agent_type"].as_str().unwrap_or_default()
}
fn name(value: &Value) -> String {
    match key(value) {
        "codex" => "星河",
        "claude_code" => "远山",
        "open_code" => "云舟",
        "gemini" => "流光",
        "open_claw" => "开放之爪",
        "cline" => "逐风",
        "hermes" => "赫尔墨斯",
        "code_buddy" => "青岚",
        "kimi_code" => "月白",
        "pi" => "墨川",
        "grok" => "知微",
        _ => value["name"].as_str().unwrap_or("智能体"),
    }
    .into()
}
