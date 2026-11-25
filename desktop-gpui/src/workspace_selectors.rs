use crate::{
    selector_data::{Model, Selection},
    selector_state::Scope,
    workspace::Workspace,
};
use gpui_kit::*;
use serde_json::{json, Value};

impl Workspace {
    pub(crate) fn selector_scope(&self) -> Scope {
        (
            self.selected
                .as_ref()
                .map_or_else(|| self.agent.clone(), |s| s.agent_type.clone()),
            self.selected.as_ref().map(|s| s.id),
        )
    }
    pub(crate) fn selector_selection(&self) -> Selection {
        self.controls.selection(
            &self.selector_scope(),
            self.selected.as_ref().and_then(|s| s.model.as_deref()),
        )
    }
    pub(crate) fn load_models(&mut self, retry: bool, cx: &mut Context<Self>) {
        let scope = self.selector_scope();
        if scope.0.is_empty() || !self.home.account.profile.logged_in {
            return;
        }
        let catalog = self.controls.catalogs.entry(scope.0.clone()).or_default();
        if catalog.loading || (!retry && (!catalog.models.is_empty() || catalog.error.is_some())) {
            return;
        }
        catalog.loading = true;
        catalog.error = None;
        let epoch = self.controls.epoch;
        let agent = scope.0;
        self.run(
            cx,
            {
                let agent = agent.clone();
                move |api| {
                    let data = api.call("iyw_account_list_models", json!({"agentType":agent}))?;
                    Model::parse(&data)
                }
            },
            move |s, result, cx| {
                if s.controls.epoch != epoch {
                    return;
                }
                let catalog = s.controls.catalogs.entry(agent).or_default();
                catalog.loading = false;
                catalog.revision += 1;
                match result {
                    Ok(models) => catalog.models = models,
                    Err(error) => catalog.error = Some(error),
                }
                let urls = catalog
                    .models
                    .iter()
                    .take(16)
                    .filter_map(|m| m.icon.clone())
                    .collect();
                s.load_selector_icons(urls, cx);
            },
        );
    }
    pub(crate) fn set_selector(&mut self, key: String, value: String, cx: &mut Context<Self>) {
        if self.controls.saving.is_some() || self.pending || self.busy {
            return;
        }
        let scope = self.selector_scope();
        let mut selected = self.selector_selection();
        if key == "mode" {
            selected.mode = Some(value.clone());
        } else {
            if key == "model" {
                selected = self.controls.model_choice(&scope, &value, selected);
            }
            selected.values.insert(key.clone(), value.clone());
        }
        selected.dirty = true;
        self.controls.error = None;
        let Some(connection) = self.connection.clone() else {
            self.controls.save(&scope, selected, &key);
            cx.notify();
            return;
        };
        let epoch = self.controls.epoch;
        self.controls.saving = Some(scope.clone());
        self.run(
            cx,
            {
                let (key, value, conn) = (key.clone(), value.clone(), connection.clone());
                move |api| api.set_selector(&conn, (&key, &value))
            },
            move |s, result, _| {
                if s.controls.epoch != epoch {
                    return;
                }
                s.controls.saving = None;
                if s.connection.as_deref() != Some(&connection) || s.selector_scope() != scope {
                    return;
                }
                match result {
                    Ok(_) => {
                        selected.dirty = false;
                        s.controls
                            .awaiting
                            .insert(scope.clone(), (key.clone(), value.clone()));
                        s.controls.save(&scope, selected, &key);
                    }
                    Err(error) => s.controls.error = Some(format!("设置未应用：{error}")),
                }
            },
        );
        cx.notify();
    }
    pub(crate) fn load_selector_icons(&mut self, urls: Vec<String>, cx: &mut Context<Self>) {
        let epoch = self.controls.epoch;
        for url in urls {
            if self.controls.icons.contains_key(&url) {
                continue;
            }
            self.controls.icons.insert(url.clone(), None);
            let image_url = url.clone();
            self.run(
                cx,
                move |api| api.account_image(&image_url),
                move |s, result, _| {
                    if s.controls.epoch == epoch {
                        s.controls.icons.insert(url, result.ok());
                    }
                },
            );
        }
    }
    pub(super) fn sync_selectors(&mut self, data: &Value) {
        let scope = self.selector_scope();
        if self.controls.saving.is_some()
            || self
                .controls
                .selections
                .get(&scope)
                .is_some_and(|s| s.dirty)
        {
            return;
        }
        if let Some((id, expected)) = self.controls.awaiting.get(&scope) {
            let confirmed = if id == "mode" {
                data["current_mode"] == *expected || data["modes"]["current_mode_id"] == *expected
            } else {
                data["config_options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|s| s["id"] == *id && s["kind"]["current_value"] == *expected)
            };
            if !confirmed {
                return;
            }
            self.controls.awaiting.remove(&scope);
        }
        let mut selected = self.selector_selection();
        if let Some(mode) = data["current_mode"]
            .as_str()
            .or_else(|| data["modes"]["current_mode_id"].as_str())
        {
            selected.mode = Some(mode.into());
        }
        for item in data["config_options"].as_array().into_iter().flatten() {
            if let (Some(id), Some(value)) =
                (item["id"].as_str(), item["kind"]["current_value"].as_str())
            {
                selected.values.insert(id.into(), value.into());
            }
        }
        self.controls.selections.insert(scope, selected);
    }
}
impl crate::service::Service {
    pub(crate) fn set_selector(
        &self,
        conn: &str,
        (id, value): (&str, &str),
    ) -> Result<Value, String> {
        if id == "mode" {
            self.call("acp_set_mode", json!({"connectionId":conn,"modeId":value}))
        } else {
            self.call(
                "acp_set_config_option",
                json!({"connectionId":conn,"configId":id,"valueId":value}),
            )
        }
    }
    pub(crate) fn apply_selection(&self, conn: &str, selection: &Selection) -> Result<(), String> {
        if !selection.dirty {
            return Ok(());
        }
        let snapshot: Option<Value> =
            self.call("acp_get_session_snapshot", json!({"connectionId":conn}))?;
        let data = snapshot.unwrap_or(Value::Null);
        if let Some(mode) = &selection.mode {
            if data["current_mode"] != *mode && data["modes"]["current_mode_id"] != *mode {
                self.set_selector(conn, ("mode", mode))?;
            }
        }
        // 模型先确认，再应用依赖该模型的能力选项。
        if let Some(model) = selection.values.get("model") {
            self.apply_config(conn, ("model", model), &data)?;
        }
        let data = self
            .call::<Option<Value>>("acp_get_session_snapshot", json!({"connectionId":conn}))?
            .unwrap_or(Value::Null);
        for (id, value) in &selection.values {
            if id != "model" {
                self.apply_config(conn, (id, value), &data)?;
            }
        }
        Ok(())
    }
    fn apply_config(
        &self,
        conn: &str,
        (id, value): (&str, &str),
        snapshot: &Value,
    ) -> Result<(), String> {
        let confirmed = snapshot["config_options"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|s| s["id"] == id && s["kind"]["current_value"] == value);
        if !confirmed {
            self.set_selector(conn, (id, value))?;
        }
        Ok(())
    }
}
#[path = "model_behavior_save.rs"]
mod behavior_save;
