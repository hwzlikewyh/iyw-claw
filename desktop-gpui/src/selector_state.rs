use crate::selector_data::{definitions, Model, Selection, Setting};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

pub(crate) type Scope = (String, Option<i32>);
#[derive(Default)]
pub(crate) struct Catalog {
    pub revision: u64,
    pub models: Vec<Model>,
    pub loading: bool,
    pub error: Option<String>,
}
#[derive(Default, Serialize, Deserialize)]
struct Preferences {
    mode: Option<String>,
    values: BTreeMap<String, String>,
    models: HashMap<String, BTreeMap<String, String>>,
}
#[derive(Default)]
pub(crate) struct Controls {
    pub compact: bool,
    pub compact_tab: Option<String>,
    pub catalogs: HashMap<String, Catalog>,
    pub selections: HashMap<Scope, Selection>,
    pub saving: Option<Scope>,
    pub error: Option<String>,
    pub icons: HashMap<String, Option<std::sync::Arc<gpui_kit::Image>>>,
    pub awaiting: HashMap<Scope, (String, String)>,
    pub epoch: u64,
    preferences: HashMap<String, Preferences>,
}
impl Controls {
    pub fn load() -> Self {
        let preferences = location()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        Self {
            preferences,
            ..Default::default()
        }
    }
    pub fn reset_account(&mut self) {
        self.epoch += 1;
        self.catalogs.clear();
        self.icons.clear();
        self.awaiting.clear();
        self.selections.clear();
        self.saving = None;
        self.error = None;
    }
    pub fn selection(&self, scope: &Scope, stored_model: Option<&str>) -> Selection {
        let prefs = self.preferences.get(&scope.0);
        let mut selected = self
            .selections
            .get(scope)
            .cloned()
            .unwrap_or_else(|| Selection {
                mode: prefs.and_then(|p| p.mode.clone()),
                values: prefs.map(|p| p.values.clone()).unwrap_or_default(),
                dirty: false,
            });
        let definition = definitions().get(&scope.0);
        if selected.mode.is_none() {
            selected.mode = definition.and_then(|d| d.default_mode.clone());
        }
        if let Some(d) = definition {
            for setting in &d.settings {
                selected
                    .values
                    .entry(setting.id.clone())
                    .or_insert_with(|| setting.current.clone());
            }
        }
        let models = self
            .catalogs
            .get(&scope.0)
            .map(|c| c.models.as_slice())
            .unwrap_or_default();
        if !selected.values.contains_key("model") {
            if let Some(model) = stored_model.or_else(|| models.first().map(|m| m.id.as_str())) {
                selected.values.insert("model".into(), model.into());
            }
        }
        if let Some(model) = selected.values.get("model").cloned() {
            if let Some(values) = prefs.and_then(|p| p.models.get(&model)) {
                for (key, value) in values {
                    selected
                        .values
                        .entry(key.clone())
                        .or_insert_with(|| value.clone());
                }
            }
        }
        if let (Some(d), Some(model)) = (
            definition,
            models
                .iter()
                .find(|m| Some(&m.id) == selected.values.get("model")),
        ) {
            for setting in model.behavior(d, &selected) {
                selected.values.insert(setting.id, setting.current);
            }
        }
        selected
    }
    pub fn settings(&self, scope: &Scope, selected: &Selection) -> Vec<Setting> {
        let Some(d) = definitions().get(&scope.0) else {
            return Vec::new();
        };
        let mut settings = Vec::new();
        if !d.modes.is_empty() {
            settings.push(Setting {
                id: "mode".into(),
                label: "权限模式".into(),
                current: selected.mode.clone().unwrap_or_default(),
                options: d.modes.clone(),
            });
        }
        if let Some(model) = self.catalogs.get(&scope.0).and_then(|c| {
            c.models
                .iter()
                .find(|m| Some(&m.id) == selected.values.get("model"))
        }) {
            settings.extend(model.behavior(d, selected));
        }
        settings.extend(d.settings.iter().map(|s| {
            Setting {
                current: selected
                    .values
                    .get(&s.id)
                    .cloned()
                    .unwrap_or_else(|| s.current.clone()),
                ..s.clone()
            }
        }));
        settings
    }
    pub fn save(&mut self, scope: &Scope, selected: Selection, changed: &str) {
        let pref = self.preferences.entry(scope.0.clone()).or_default();
        if changed == "mode" {
            pref.mode = selected.mode.clone();
        } else if changed != "model" {
            if let Some(value) = selected.values.get(changed) {
                if model_setting(changed) {
                    if let Some(model) = selected.values.get("model") {
                        pref.models
                            .entry(model.clone())
                            .or_default()
                            .insert(changed.into(), value.clone());
                    }
                } else {
                    pref.values.insert(changed.into(), value.clone());
                }
            }
        }
        self.selections.insert(scope.clone(), selected);
        if let Some(path) = location() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let result = serde_json::to_vec(&self.preferences)
                .map_err(|e| e.to_string())
                .and_then(|data| std::fs::write(path, data).map_err(|e| e.to_string()));
            if let Err(error) = result {
                self.error = Some(format!("选择已应用，偏好保存失败：{error}"));
            }
        }
    }
}
pub(crate) fn model_setting(id: &str) -> bool {
    id.contains("reasoning")
        || id.contains("effort")
        || id.contains("thought")
        || matches!(id, "context_window" | "compaction_threshold")
}
fn location() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("iyw-claw-gpui-workspace")
            .join("selector-prefs.json"),
    )
}
