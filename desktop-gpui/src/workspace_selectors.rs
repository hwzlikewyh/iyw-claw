use crate::{
    selector_data::Selection,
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
        self.load_agent_models((self.selector_scope().0, retry), cx);
    }
    pub(crate) fn load_agent_models(&mut self, (agent,retry):(String,bool), cx:&mut Context<Self>) {
        if agent.is_empty() || !self.home.account.profile.logged_in {
            return;
        }
        let catalog = self.controls.catalogs.entry(agent.clone()).or_default();
        if !catalog.should_load(retry) {
            return;
        }
        catalog.loading = true;
        catalog.error = None;
        cx.notify();
        let epoch = self.controls.epoch;
        self.run(
            cx,
            {
                let agent = agent.clone();
                move |api| api.agent_model_catalog(&agent)
            },
            move |s, result, cx| {
                if s.controls.epoch != epoch {
                    return;
                }
                let catalog = s.controls.catalogs.entry(agent.clone()).or_default();
                catalog.loading = false;
                catalog.revision += 1;
                catalog.fetched_at = Some(std::time::Instant::now());
                match result {
                    Ok((models, routes)) => {
                        catalog.models = models;
                        catalog.routes = routes;
                    }
                    Err(error) => catalog.error = Some(error),
                }
                let urls = catalog
                    .models
                    .iter()
                    .take(16)
                    .filter_map(|m| m.icon.clone())
                    .collect();
                s.load_selector_icons(urls, cx);
                if s.selector_scope().0 == agent && s.controls.catalogs[&agent].error.is_none() { s.prepare_session(cx); }
            },
        );
    }
    pub(crate) fn set_selector(&mut self, key: String, value: String, cx: &mut Context<Self>) {
        if self.pending || self.busy || self.delivery.dispatching(self.tab_id()) { return; }
        let scope = self.selector_scope();
        if self.controls.saving.is_some() {
            if key=="model" && self.controls.saving.as_ref()==Some(&scope)
                && self.controls.requested_model.as_ref()!=Some(&value) {
                self.controls.requested_model=Some(value.clone());
                self.controls.queued_model=Some(value);
                cx.notify();
            }
            return;
        }
        let mut selected = self.selector_selection();
        if key == "model" { self.controls.failed_model = None; }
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
        let Some(connection) = self.connection.clone().filter(|_| self.selected.is_some()) else {
            self.controls.save(&scope, selected, &key);
            self.preparation = None;
            self.prepare_session(cx);
            cx.notify();
            return;
        };
        let epoch = self.controls.epoch;
        let workspace_epoch = self.epoch;
        self.controls.saving = Some(scope.clone());
        self.controls.requested_model=(key=="model").then(||value.clone());
        self.run(
            cx,
            {
                let (key, value, conn) = (key.clone(), value.clone(), connection.clone());
                let agent = scope.0.clone();
                move |api| api.set_selector((&conn, &agent), (&key, &value))
            },
            move |s, result, cx| {
                if s.controls.epoch != epoch || s.epoch != workspace_epoch {
                    return;
                }
                s.controls.saving = None;
                s.controls.requested_model=None;
                let queued=s.controls.queued_model.take();
                if s.selector_scope() != scope { return; }
                if s.connection.as_deref() != Some(&connection) {
                    if let Some(next) = queued.or_else(|| (key == "model").then_some(value)) {
                        s.set_selector("model".into(), next, cx);
                    }
                    return;
                }
                match result {
                    Ok(snapshot) => s.controls.save_runtime((&scope, selected), (key, value), snapshot),
                    Err(error) => {
                        if crate::request_error::connection_error(&error).is_some() {
                            s.controls.queued_model = queued;
                            s.recover_setting(connection, (selected, key, value), cx);
                            return;
                        }
                        eprintln!("会话设置未确认，conversation={:?}, setting={key}：{error}",scope.1);
                        s.controls.error=Some(if key=="model" {
                            s.controls.failed_model = Some(value);
                            "模型切换失败，运行时未确认所选模型。请重新选择后发送。".into()
                        }else{crate::request_error::setting_error(&error)});
                    }
                }
                if let Some(next)=queued{s.set_selector("model".into(),next,cx);}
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
                move |api| api.catalog_icon(&image_url),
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
        let options = &data["config_options"];
        if options.is_array() && self.controls.live_options.get(&scope) != Some(options) {
            self.controls.live_options.insert(scope.clone(), options.clone());
        }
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
                crate::selector_compat::current(options, (id, expected))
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
        selected.read_options(options);
        self.controls.selections.insert(scope, selected);
    }
}
impl crate::service::Service {
    pub(crate) fn set_selector(
        &self,
        (conn, agent): (&str, &str),
        (id, value): (&str, &str),
    ) -> Result<Value, String> {
        if id == "mode" {
            return self.write_selector(conn, (id, value));
        }
        let data = self.selector_snapshot(conn)?;
        let options = &data["config_options"];
        let (key, value) = crate::selector_compat::resolve_session(&data, agent, (id, value))
            .ok_or("当前会话不支持该设置值，请重新选择当前可用选项")?;
        if crate::selector_compat::current(options, (&key, &value)) {
            return Ok(data);
        }
        self.write_selector(conn, (&key, &value))?;
        let updated = self.selector_snapshot(conn)?;
        if id == "model" && !self.confirm_model_write(&updated, (conn, agent), &value) {
            return Err("运行时尚未确认所选模型，请重新选择后发送".into());
        }
        Ok(updated)
    }
    pub(super) fn selector_snapshot(&self, conn: &str) -> Result<Value, String> {
        self.snapshot(conn.to_owned())?
            .ok_or_else(|| "会话已断开，请重新连接后设置".into())
    }
    pub(super) fn write_selector(&self, conn: &str, (id, value): (&str, &str)) -> Result<Value, String> {
        if id == "model" { self.forget_model(Some(conn)); }
        if id == "mode" {
            self.call("acp_set_mode", json!({"connectionId":conn,"modeId":value}))
        } else {
            self.call(
                "acp_set_config_option",
                json!({"connectionId":conn,"configId":id,"valueId":value}),
            )
        }
    }
    pub(crate) fn apply_selection(&self, (conn, agent): (&str, &str), selection: &Selection) -> Result<(), String> {
        if !selection.dirty {
            return Ok(());
        }
        let mut data = self.selector_snapshot(conn)?;
        if let Some(mode) = &selection.mode {
            if data["current_mode"] != *mode && data["modes"]["current_mode_id"] != *mode {
                self.write_selector(conn, ("mode", mode))?;
            }
        }
        if let Some(model) = selection.values.get("model") {
            if self.apply_config((conn, agent), ("model", model), &data)? {
                // 仅模型实际切换后重新读取选项；其它配置复用同一份快照。
                data = self.selector_snapshot(conn)?;
                if !self.confirm_model_write(&data, (conn, agent), model) {
                    return Err("运行时尚未确认所选模型，草稿已保留".into());
                }
            }
        }
        for (id, value) in &selection.values {
            if id != "model" {
                self.apply_config((conn, agent), (id, value), &data)?;
            }
        }
        Ok(())
    }
    fn apply_config(
        &self,
        (conn, agent): (&str, &str),
        (id, value): (&str, &str),
        snapshot: &Value,
    ) -> Result<bool, String> {
        let options = &snapshot["config_options"];
        let Some((key, value)) = crate::selector_compat::resolve_session(snapshot, agent, (id, value)) else {
            if id == "model" {
                return Err("当前会话不支持所选模型，请重新选择".into());
            }
            // 偏好来自其它模型或旧目录时，不向内核提交未公布的选项。
            return Ok(false);
        };
        if crate::selector_compat::current(options, (&key, &value)) {
            return Ok(false);
        }
        self.write_selector(conn, (&key, &value))?;
        Ok(true)
    }
}
#[path = "model_behavior_save.rs"]
mod behavior_save;
