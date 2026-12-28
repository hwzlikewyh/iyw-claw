use super::*;
use iyw_claw_lib::commands::scenario_cases::{ScenarioCase, ScenarioCasesCatalog};
use serde_json::json;
use std::time::{Duration, Instant};

const REUSE: Duration = Duration::from_secs(45);

#[derive(Default)]
pub(crate) struct Catalog {
    pub(super) cases: Vec<ScenarioCase>,
    requested: Option<Instant>,
    generation: u64,
}

impl Workspace {
    pub(crate) fn reset_home(&mut self) {
        self.home.catalog.generation += 1;
        self.home.catalog.requested = None;
        self.home.catalog.cases.clear();
        self.home.scenarios = None;
        self.home.category.clear();
        self.home.scenario_images.clear();
    }

    pub fn load_home(&mut self, cx: &mut Context<Self>) {
        if !self.home.account.checked || self.home.account.profile.workspace_pending {
            return;
        }
        let catalog = &mut self.home.catalog;
        if catalog.requested.is_some_and(|at| at.elapsed() < REUSE) {
            return;
        }
        catalog.requested = Some(Instant::now());
        catalog.generation += 1;
        let request = catalog.generation;
        if self.home.account.profile.logged_in {
            self.load_cases(request, cx);
        }
        self.run(
            cx,
            |api| api.call::<Value>("scenarios_catalog", json!({})),
            move |this, result, cx| {
                if request != this.home.catalog.generation {
                    return;
                }
                this.apply_home_catalog(result, cx);
            },
        );
    }

    fn load_cases(&self, request: u64, cx: &mut Context<Self>) {
        self.run(
            cx,
            |api| api.call::<ScenarioCasesCatalog>("scenario_cases_catalog", json!({})),
            move |s, result, _| {
                if s.home.catalog.generation != request {
                    return;
                }
                let cases = &mut s.home.catalog.cases;
                match result {
                    Ok(mut catalog) => {
                        catalog.items.sort_by_key(|item| item.sort_order);
                        *cases = catalog.items;
                    }
                    Err(_) => {
                        eprintln!("读取场景案例目录失败");
                        cases.clear();
                    }
                }
            },
        );
    }

    fn apply_home_catalog(&mut self, result: Result<Value, String>, cx: &mut Context<Self>) {
        let mut catalog = match result {
            Ok(value) => value,
            Err(error) => {
                self.home.catalog.requested = None;
                self.home.scenarios = Some(Err(error));
                self.home.scenario_images.clear();
                return;
            }
        };
        if let Some(entries) = catalog["scenarios"].as_array_mut() {
            entries.sort_by_key(|entry| entry["sortOrder"].as_i64().unwrap_or_default());
        }
        let categories = catalog["categories"].as_array().into_iter().flatten();
        let entries = catalog["scenarios"].as_array().into_iter().flatten();
        let active = categories
            .clone()
            .find(|c| c["key"] == self.home.category)
            .or_else(|| categories.clone().find(|c| entries.clone().any(|e| e["categoryKey"] == c["key"])))
            .or_else(|| categories.into_iter().next());
        if let Some(category) = active {
            self.home.category = category["key"].as_str().unwrap_or_default().into();
        }
        self.home.scenario_images.retain(|url, _| entries.clone().any(|item| item["icon"] == *url));
        self.home.scenarios = Some(Ok(std::rc::Rc::new(catalog)));
        self.load_scenario_images(cx);
    }
}
