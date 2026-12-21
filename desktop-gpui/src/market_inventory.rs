use super::*;
use crate::{composer_source_menu::Scope, motion::DialogLayout, native_dialog::NativeDialog};
use gpui_kit::component::ActiveTheme;
use serde::Deserialize;
use std::rc::Rc;

#[path = "inventory_grid.rs"] mod grid;
#[path = "inventory_skill_dialog.rs"] mod dialog;
#[path = "inventory_connectors.rs"] mod connectors;
#[path = "inventory_confirm.rs"] mod confirm;
#[path = "inventory_actions.rs"] mod actions;

pub(super) struct Inventory {
    pub(super) previous: navigation::Section,
    scope: Option<Scope>,
    pub(super) scroll: UniformListScrollHandle,
    pub(super) columns: usize,
    revision: String,
    skills: Vec<Skill>,
    agents: Vec<Agent>,
    budget: Option<Budget>,
    connectors: Vec<connectors::Connector>,
    selected: Option<(String, String)>,
    modal: Option<WeakEntity<NativeDialog>>,
    busy: bool,
    error: Option<String>,
    read: Option<Task<()>>,
    loaded: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    revision: String,
    workspace_path: Option<String>,
    skills: Vec<Skill>,
    #[serde(default)]
    description_budgets: Vec<Budget>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Budget { used_chars: usize, soft_limit_chars: usize, skill_count: usize }

#[derive(Deserialize)]
struct Agent { agent_type: String, name: String, enabled: bool, installed_version: Option<String> }

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Skill {
    skill_id: String,
    scope: String,
    name: String,
    description: Option<String>,
    status: String,
    duplicate: bool,
    conflict: bool,
    local_only: bool,
    plugin_available: bool,
    dependencies: Vec<String>,
    observations: Vec<Observation>,
    agent_states: Vec<Activation>,
    #[serde(skip)]
    search: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Observation {
    canonical_path: String,
    read_only: bool,
    ownership: String,
    market_skill_id: Option<String>,
    locations: Vec<Location>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Location { path: String, agent_types: Vec<String>, enabled: bool }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Activation {
    agent_type: String,
    actual_enabled: bool,
    effective_enabled: bool,
    required_by: Vec<String>,
}

impl Skill {
    fn key(&self) -> (String, String) { (self.scope.clone(), self.skill_id.clone()) }
    fn description(&self) -> &str {
        self.description.as_deref().filter(|v| !v.is_empty()).unwrap_or("没有可用描述")
    }
    fn item(&self) -> Item {
        Item {
            section: "skills", name: self.name.clone(), slug: self.skill_id.clone(),
            local_scope: Some(self.scope.clone()),
            id: self.observations.iter().find_map(|o| o.market_skill_id.clone()).unwrap_or_default(),
            ..Default::default()
        }
    }
}

impl Inventory {
    pub(super) fn new(previous: navigation::Section) -> Self {
        Self {
            previous, columns: 1, scroll: Default::default(), scope: None, revision: String::new(), skills: vec![], budget: None, agents: vec![],
            selected: None, modal: None, connectors: vec![], busy: false, error: None, read: None, loaded: false,
        }
    }

    fn accept(&mut self, mut snapshot: Snapshot) -> Result<(), String> {
        if self.scope.as_ref().and_then(|s| s.path.as_ref()) != snapshot.workspace_path.as_ref() {
            return Err("工作区已变化，请刷新技能列表。".into());
        }
        snapshot.skills.retain(|skill| skill.observations.iter().any(|o| !o.read_only && o.ownership != "agent_builtin"));
        for skill in &mut snapshot.skills {
            skill.search = format!("{} {} {}", skill.name, skill.skill_id, skill.description.as_deref().unwrap_or_default()).to_lowercase();
        }
        self.revision = snapshot.revision;
        self.skills = snapshot.skills;
        self.budget = snapshot.description_budgets.into_iter().max_by_key(|b| b.used_chars);
        self.loaded = true;
        Ok(())
    }

    fn selected_skill(&self) -> Option<&Skill> {
        let (scope, id) = self.selected.as_ref()?;
        self.skills.iter().find(|row| &row.scope == scope && &row.skill_id == id)
    }
}

impl Market {
    pub(super) fn local_inventory(&self) -> bool {
        self.inventory.is_some() && self.section != "plugins"
    }

    fn inventory_busy(&self) -> bool {
        self.inventory.as_ref().is_some_and(|v| v.busy)
    }

    pub(super) fn refreshing(&self) -> bool {
        if !self.local_inventory() { return self.loading(); }
        self.inventory.as_ref().is_some_and(|inv| inv.read.is_some() || inv.busy)
    }

    pub(super) fn inventory_changed(&mut self) {
        if let Some(inv) = &self.inventory {
            inv.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
    }

    pub(super) fn refresh_view(&mut self, cx: &mut Context<Self>) {
        if self.local_inventory() { self.refresh_inventory(cx); } else { self.reload(cx); }
    }

    pub(super) fn refresh_inventory(&mut self, cx: &mut Context<Self>) {
        let Some(inv) = &mut self.inventory else { return };
        if inv.busy || inv.read.is_some() { return; }
        let Some(owner) = self.owner.upgrade() else { return };
        let scope = Scope::of(owner.read(cx));
        if inv.scope.as_ref().is_some_and(|previous| *previous != scope) {
            inv.loaded = false;
            inv.skills.clear();
            inv.connectors.clear();
            inv.selected = None;
        }
        inv.scope = Some(scope.clone());
        inv.error = None;
        let service = self.api.clone();
        let connectors = self.section == "connectors";
        inv.read = Some(cx.spawn(async move |market, cx| {
            let path = scope.path.clone();
            let response = cx.background_executor().spawn(async move {
                load_inventory(&service, connectors, path)
            }).await;
            let _ = market.update(cx, |s, cx| {
                let current = s.current_inventory(&scope, cx);
                let Some(inv) = &mut s.inventory else { return };
                inv.read = None;
                if !current {
                    inv.loaded = false;
                    inv.error = Some("工作区已切换，请刷新列表。".into());
                    cx.notify();
                    return;
                }
                let result = match response {
                    Ok(Content::Skills(snapshot, agents)) => {
                        inv.agents = agents;
                        inv.accept(snapshot)
                    }
                    Ok(Content::Connectors(rows)) => {
                        s.connector_ids = rows.iter().map(|v| v.id.clone()).collect();
                        inv.connectors = rows;
                        inv.loaded = true;
                        Ok(())
                    }
                    Err(error) => Err(error),
                };
                inv.error = result.err().map(public_error);
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn current_inventory(&self, scope: &Scope, cx: &App) -> bool {
        self.inventory.as_ref().and_then(|v| v.scope.as_ref()) == Some(scope)
            && self.owner.upgrade().is_some_and(|w| Scope::of(w.read(cx)) == *scope)
    }

    pub(super) fn browse_button(&self, cx: &Context<Self>) -> Button {
        Button::new("inventory-browse").small().ghost().h_8().rounded_full()
            .label("浏览市场").disabled(self.reference.busy())
            .on_click(cx.listener(|s, _, _, cx| s.leave_inventory(cx)))
    }

    pub(super) fn inventory_content(&self, cx: &Context<Self>) -> Div {
        let Some(inv) = &self.inventory else { return div() };
        let c = Colors::get(cx);
        let mut view = v_flex().flex_1().min_h_0().min_w_0();
        if self.section == "connectors" { view = view.child(h_flex().child(self.browse_button(cx))); }
        if let Some(error) = &inv.error {
            view = view.child(h_flex().gap_2().p_3().text_sm().text_color(c.danger())
                .child(div().flex_1().child(error.clone()))
                .child(Button::new("retry-inventory").small().outline().rounded_full().label("重试")
                    .disabled(self.refreshing()).on_click(cx.listener(|s, _, _, cx| s.refresh_inventory(cx)))));
        }
        if !inv.loaded {
            return view.when(inv.read.is_some(), |v| v.child(div().py_8().text_center().text_sm()
                .text_color(c.muted_fg).child("正在加载…")));
        }
        let query = self.query.read(cx).value().trim().to_lowercase();
        if self.section == "connectors" {
            view.child(self.connector_list(inv, &query, cx))
        } else {
            view.child(self.inventory_grid(inv, &query, cx))
        }
    }
}

fn public_error(error: String) -> String {
    crate::request_error::sanitize(error.splitn(3, " · ").last().unwrap_or(&error))
}

enum Content {
    Skills(Snapshot, Vec<Agent>),
    Connectors(Vec<connectors::Connector>),
}

fn load_inventory(api: &Service, connectors: bool, path: Option<String>) -> Result<Content, String> {
    if connectors {
        return api.call("mcp_scan_local", json!({})).map(Content::Connectors);
    }
    let snapshot = api.call("skill_inventory_list", json!({"workspacePath":path}))?;
    let mut agents: Vec<Agent> = api.call("acp_list_agents", json!({}))?;
    agents.retain(|a| a.enabled && a.installed_version.as_ref().is_some_and(|v| !v.is_empty()));
    Ok(Content::Skills(snapshot, agents))
}
