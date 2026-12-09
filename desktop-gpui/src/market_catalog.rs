use super::{Page, Workspace};
use crate::{appearance::Colors, service::Service};
use gpui_kit::{
    assets::IconName,
    component::{button::{Button, ButtonVariants}, h_flex, input::{Input, InputEvent, InputState}, v_flex, Disableable, Icon, Sizable},
    prelude::FluentBuilder, *,
};
use serde_json::{json, Value};
use std::collections::HashSet;

#[path = "market_catalog_view.rs"]
mod view;
const BATCH: usize = 50;
const PAGE_SIZES: [usize; 3] = [6, 12, 24];
const SECTIONS: [(&str, &str); 4] = [("all","全部"),("skills","技能"),("connectors","连接器"),("plugins","插件")];

pub(super) fn index_section(path: &str) -> Option<&'static str> {
    match path {
        "/native-market" => Some("all"),
        "/native-market?section=connectors" => Some("connectors"),
        "/native-market?section=plugins" => Some("plugins"),
        _ => None,
    }
}

struct Item { id: String, section: &'static str, name: String, summary: String, source: String, version: String, search: String }
struct Market {
    api: Service, owner: WeakEntity<Workspace>, query: Entity<InputState>,
    items: Vec<Item>, section: &'static str, source: String, page: usize, size: usize,
    generation: u64, pending: usize, errors: Vec<String>,
}

impl Workspace {
    pub(super) fn open_market(&mut self, section: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        if !self.home.account.profile.logged_in { self.refresh_account(w, cx); return; }
        self.file_task.take();
        self.page_request.take();
        self.preview.take();
        let owner = cx.weak_entity();
        let entity = cx.new(|cx| {
            let query = cx.new(|cx| InputState::new(w, cx).placeholder("搜索能力"));
            cx.subscribe(&query, |s: &mut Market, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) { s.page = 1; cx.notify(); }
            }).detach();
            let mut state = Market { api, owner, query, items: Vec::new(), section, source: String::new(), page: 1,
                size: PAGE_SIZES[0], generation: 0, pending: 0, errors: Vec::new() };
            state.reload(cx);
            state
        });
        self.page_view = Some(("能力市场".into(), Page::Native(entity.into())));
        cx.notify();
    }
}

impl Market {
    fn reload(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        self.items.clear();
        self.errors.clear();
        self.pending = 2;
        self.page = 1;
        for connectors in [false, true] {
            let api = self.api.clone();
            let generation = self.generation;
            cx.spawn(async move |owner, cx| {
                let result = load_catalog((&owner, generation), api, connectors, cx).await;
                let _ = owner.update(cx, |s, cx| {
                    if s.generation != generation { return; }
                    s.pending -= 1;
                    if let Err(error) = result { s.errors.push(error); }
                    cx.notify();
                });
            }).detach();
        }
        cx.notify();
    }

    fn navigate(&self, query: &str, w: &mut Window, cx: &mut Context<Self>) {
        let route = format!("/native-market?{query}");
        let _ = self.owner.update(cx, |s, cx| s.open_page("市场详情与管理", &route, w, cx));
    }
}

async fn load_catalog((owner, generation): (&WeakEntity<Market>, u64), api: Service, connectors: bool, cx: &mut AsyncApp) -> Result<(), String> {
    let providers: Vec<String> = if connectors {
        let rows: Vec<Value> = api.read_async(cx.background_executor(), "mcp_list_marketplaces", json!({})).await?;
        rows.iter().filter_map(|v| v["id"].as_str().map(str::to_owned)).collect()
    } else { vec![String::new()] };
    for provider in providers {
        let mut seen = HashSet::new();
        for page in 1usize.. {
            if !owner.update(cx, |s, _| s.generation == generation).unwrap_or(false) { return Ok(()); }
            let (mut items, more) = if connectors {
                let rows: Vec<Value> = api.read_async(cx.background_executor(), "mcp_search_marketplace",
                    json!({"providerId":provider,"offset":(page-1)*BATCH,"limit":BATCH})).await?;
                let more = rows.len() == BATCH;
                (rows.iter().filter_map(|v| Item::read(v, Some(&provider))).collect::<Vec<_>>(), more)
            } else {
                let data: Value = api.read_async(cx.background_executor(), "skill_market_list",
                    json!({"params":{"view":"market","publisherType":"all","page":page,"pageSize":BATCH}})).await?;
                let rows = data["items"].as_array().ok_or("无法读取技能目录")?;
                let more = data["total"].as_u64().map_or(rows.len() == BATCH, |n| (page * BATCH) < n as usize) && !rows.is_empty();
                (rows.iter().filter_map(|v| Item::read(v,None)).collect(), more)
            };
            items.retain(|i| seen.insert(i.id.clone()));
            if more && items.is_empty() { return Err("市场返回重复页，请刷新重试。".into()); }
            let _ = owner.update(cx, |s, cx| {
                if s.generation == generation {
                    s.items.extend(items);
                    s.items.sort_by(|a,b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
                    cx.notify();
                }
            });
            if !more { break; }
        }
    }
    Ok(())
}

impl Item {
    fn read(row: &Value, provider: Option<&str>) -> Option<Self> {
        let (id, name, summary, version, section, source) = match provider {
            Some(provider) => (&row["server_id"], &row["name"], &row["description"], &row["latest_version"], "connectors",provider),
            None => (&row["id"], &row["displayName"], &row["summary"], &row["currentVersion"]["version"],
                if row["currentVersion"]["packageType"] == "plugin" { "plugins" } else { "skills" },
                if row["audience"] == "organization" { "organization" } else { row["publisherType"].as_str().unwrap_or("") }),
        };
        let name = name.as_str()?.to_owned();
        let summary = summary.as_str().unwrap_or("").to_owned();
        let search = format!("{name} {summary} {source} {} {}", row["category"], row["tags"]).to_lowercase();
        Some(Self { id:id.as_str()?.to_owned(), name, summary, version:version.as_str().unwrap_or("").to_owned(),section, source:source.to_owned(),search })
    }
    fn route(&self) -> String {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("section",self.section);
        if self.section == "connectors" { query.append_pair("server",&self.id).append_pair("provider",&self.source); }
        else { query.append_pair("item",&self.id); }
        query.finish()
    }
}
