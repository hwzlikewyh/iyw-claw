use super::{Page, Workspace};
use crate::{appearance::Colors, service::Service};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex, Disableable, Icon, Sizable,
    },
    prelude::FluentBuilder,
    *,
};
use serde_json::{json, Value};
use std::collections::HashSet;

#[path = "market_reference.rs"]
mod reference;
#[path = "market_catalog_view.rs"]
mod view;
const BATCH: usize = 50;
const PAGE_SIZES: [usize; 3] = [6, 12, 24];
const SECTIONS: [(&str, &str); 4] =
    [("all", "全部"), ("skills", "技能"), ("connectors", "连接器"), ("plugins", "插件")];

pub(super) fn index_section(path: &str) -> Option<&'static str> {
    match path {
        "/native-market" => Some("all"),
        "/native-market?section=skills" => Some("skills"),
        "/native-market?section=connectors" => Some("connectors"),
        "/native-market?section=plugins" => Some("plugins"),
        _ => None,
    }
}

#[path = "market_detail.rs"]
mod detail;
#[path = "market_card.rs"]
mod card;
#[path = "market_controls.rs"]
mod controls;
#[path = "market_navigation.rs"]
mod navigation;
#[path = "market_inventory.rs"]
mod inventory;
#[path = "market_connector_tasks.rs"]
mod connector_tasks;
#[path = "market_connector_oauth.rs"] mod connector_oauth;
#[path = "market_connector_setup.rs"] mod connector_setup;

#[path = "market_item.rs"]
mod item;
#[path = "market_pagination.rs"]
mod pagination;
use item::Item;
const SEARCH: &str = "搜索名称、摘要、slug 或标签";
struct Market {
    inventory: Option<inventory::Inventory>,
    installs: connector_tasks::Installs,
    visited: std::collections::HashMap<&'static str, navigation::Section>,
    layout: pagination::Layout,
    scroll: ScrollHandle,
    first_title: FocusHandle,
    icons: card::Icons,
    category: String,
    automatic: bool,
    reference: reference::Reference,
    connector_ids: HashSet<String>,
    api: Service,
    owner: WeakEntity<Workspace>,
    query: Entity<InputState>,
    items: Vec<Item>,
    filtered: Option<Vec<usize>>,
    section: &'static str,
    source: String,
    page: usize,
    size: usize,
    generation: u64,
    pending: usize,
    errors: Vec<String>,
}

impl Workspace {
    pub(super) fn open_market(&mut self, section: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        if !self.home.account.profile.logged_in {
            self.refresh_account(w, cx);
            return;
        }
        self.file_task.take();
        self.page_request.take();
        self.preview.take();
        let owner = cx.weak_entity();
        let entity = cx.new(|cx| {
            cx.observe_window_visibility(w, |market: &mut Market, visibility, _, cx| {
                market.sync_connector_poll(visibility.is_visible(), cx);
            }).detach();
            let query = Market::new_query(section, w, cx);
            let mut state = Market {
                inventory: None,
                installs: Default::default(),
                visited: Default::default(),
                layout: Default::default(),
                scroll: ScrollHandle::new(),
                first_title: cx.focus_handle(),
                icons: Default::default(),
                category: String::new(),
                automatic: true,
                reference: Default::default(),
                connector_ids: HashSet::new(),
                api,
                owner,
                query,
                items: Vec::new(),
                filtered: None,
                section,
                source: String::new(),
                page: 1,
                size: PAGE_SIZES[0],
                generation: 0,
                pending: 0,
                errors: Vec::new(),
            };
            state.reload(cx);
            if section == "connectors" { state.poll_installs(cx); }
            state
        });
        self.page_view = Some(("能力市场".into(), Page::Native(entity.into())));
        cx.notify();
    }
}

impl Market {
    fn reload(&mut self, cx: &mut Context<Self>) {
        if self.reference.busy() {
            return;
        }
        self.generation += 1;
        self.items.clear();
        self.filtered = None;
        self.layout.card = 0.;
        if self.automatic {
            self.size = PAGE_SIZES[0];
        }
        self.scroll.set_offset(Point::default());
        self.connector_ids.clear();
        self.reference.reset();
        self.icons = Default::default();
        self.scan_connectors(cx);
        self.errors.clear();
        self.pending = 2;
        self.page = 1;
        for connectors in [false, true] {
            let api = self.api.clone();
            let generation = self.generation;
            cx.spawn(async move |owner, cx| {
                let result = load_catalog((&owner, generation), api, connectors, cx).await;
                let _ = owner.update(cx, |s, cx| {
                    if s.generation != generation {
                        return;
                    }
                    s.pending -= 1;
                    if let Err(error) = result {
                        s.errors.push(error);
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn scan_connectors(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let generation = self.generation;
        cx.spawn(async move |owner, cx| {
            let result = api.read_async::<Vec<Value>>(cx.background_executor(), "mcp_scan_local", json!({})).await;
            let _ = owner.update(cx, |s, cx| {
                if generation != s.generation {
                    return;
                }
                match result {
                    Ok(rows) => {
                        s.connector_ids =
                            rows.iter().filter_map(|row| row["id"].as_str().map(str::to_owned)).collect()
                    }
                    Err(error) => s.errors.push(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn navigate(&self, query: &str, w: &mut Window, cx: &mut Context<Self>) {
        let route = format!("/native-market?{query}");
        let _ = self.owner.update(cx, |s, cx| s.open_page("能力市场", &route, w, cx));
    }
}

async fn load_catalog(
    (owner, generation): (&WeakEntity<Market>, u64),
    api: Service,
    connectors: bool,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let providers: Vec<(String, String)> = if connectors {
        let rows: Vec<Value> =
            api.read_async(cx.background_executor(), "mcp_list_marketplaces", json!({})).await?;
        rows.iter()
            .filter_map(|v| {
                let id = v["id"].as_str()?;
                // 兼容仍返回旧市场名称的本机服务，详情与安装继续使用原始标识。
                let label = match id {
                    "iyw_gateway" => "官方市场",
                    _ => v["name"].as_str().filter(|s| !s.trim().is_empty()).unwrap_or("连接器市场"),
                };
                Some((id.to_owned(), label.to_owned()))
            })
            .collect()
    } else {
        vec![Default::default()]
    };
    for (provider, label) in providers {
        let mut seen = HashSet::new();
        for page in 1usize.. {
            if !owner.update(cx, |s, _| s.generation == generation).unwrap_or(false) {
                return Ok(());
            }
            let (mut items, more) = if connectors {
                let rows: Vec<Value> = api
                    .read_async(
                        cx.background_executor(),
                        "mcp_search_marketplace",
                        json!({"providerId":provider,"offset":(page-1)*BATCH,"limit":BATCH}),
                    )
                    .await?;
                let more = rows.len() == BATCH;
                (rows.iter().filter_map(|v| Item::connector(v, (&provider, &label))).collect::<Vec<_>>(), more)
            } else {
                let data: Value = api
                    .read_async(
                        cx.background_executor(),
                        "skill_market_list",
                        json!({"params":{"view":"market","publisherType":"all","page":page,"pageSize":BATCH}}),
                    )
                    .await?;
                let rows = data["items"].as_array().ok_or("无法读取技能目录")?;
                let more = data["total"].as_u64().map_or(rows.len() == BATCH, |n| (page * BATCH) < n as usize)
                    && !rows.is_empty();
                (rows.iter().filter_map(Item::skill).collect(), more)
            };
            items.retain(|i| seen.insert((i.section, i.id.clone())));
            if more && items.is_empty() {
                return Err("市场返回重复页，请刷新重试。".into());
            }
            let _ = owner.update(cx, |s, cx| {
                if s.generation == generation {
                    s.items.extend(items);
                    s.items.sort_unstable_by(|a,b|a.sort_key().cmp(&b.sort_key()));
                    s.filtered=None;
                    cx.notify();
                }
            });
            if !more {
                break;
            }
        }
    }
    Ok(())
}
