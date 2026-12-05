use super::*;
use gpui_kit::component::{
    button::Button,
    menu::{DropdownMenu, PopupMenuItem},
    Disableable, Sizable,
};

impl Editor {
    pub(super) fn load_options(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let agent = self.agent.clone();
        self.revision += 1;
        let revision = self.revision;
        self.loading = true;
        cx.spawn(async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let agents =
                        api.call::<Vec<crate::service::Agent>>("acp_list_agents", json!({}))?;
                    let channels = api.call::<Vec<Value>>("list_chat_channels", json!({}))?;
                    let data = api.call("iyw_account_list_models", json!({"agentType":agent}))?;
                    let models = crate::selector_data::Model::parse(&data)?;
                    Ok::<_, String>((agents, channels, models))
                })
                .await;
            let _ = owner.update(cx, |s, cx| {
                if s.revision != revision {
                    return;
                }
                s.loading = false;
                match result {
                    Ok((agents, channels, models)) => {
                        s.agents = agents;
                        s.channels = channels;
                        s.models = models;
                        s.seed_options();
                        s.error = None;
                    }
                    Err(e) => s.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn seed_options(&mut self) {
        if !self.config.is_object() {
            self.config = json!({"config_values":{},"label_snapshot":{"config_labels":{}}});
        }
        if !self.config["config_values"].is_object() {
            self.config["config_values"] = json!({});
        }
        if !self.config["label_snapshot"].is_object() {
            self.config["label_snapshot"] = json!({"config_labels":{}});
        }
        if !self.config["label_snapshot"]["config_labels"].is_object() {
            self.config["label_snapshot"]["config_labels"] = json!({});
        }
        if let Some(def) = crate::selector_data::definitions().get(&self.agent) {
            for option in &def.settings {
                if self.config["config_values"][&option.id].is_null() {
                    self.config["config_values"][&option.id] = json!(option.current);
                }
            }
            let mode = automatic_mode(&self.agent, self.config["mode_id"].as_str());
            let selected = def.modes.iter().find(|item| Some(item.id.as_str()) == mode);
            self.config["mode_id"] = json!(selected.map(|item| &item.id));
            self.config["label_snapshot"]["mode_label"] = json!(selected.map(|item| &item.name));
        }
        if self.config["config_values"]["model"].is_null() {
            if let Some(model) = self.models.first() {
                self.config["config_values"]["model"] = json!(model.id);
            }
        }
    }
    fn choose(&mut self, key: &str, value: &str, cx: &mut Context<Self>) {
        match key {
            "agent" => {
                self.agent = value.into();
                self.config = json!({"config_values":{}});
                self.load_options(cx);
            }
            "folder" => self.folder = value.parse().ok(),
            "channel" => self.channel = value.parse().ok(),
            _ => {
                self.config["config_values"][key] = json!(value);
            }
        }
        cx.notify();
    }
    pub(super) fn selector(
        &self,
        (key, label): (&str, &str),
        (value, choices): (&str, Vec<(String, String)>),
        cx: &Context<Self>,
    ) -> AnyElement {
        let selected = choices
            .iter()
            .find(|(id, _)| id == value)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| {
                if value.is_empty() {
                    label.into()
                } else {
                    format!("{value}（当前保存值）")
                }
            });
        let owner = cx.weak_entity();
        let key = key.to_owned();
        let value = value.to_owned();
        Button::new(SharedString::from(key.clone()))
            .small()
            .outline()
            .label(selected)
            .accessibility_label(label.to_owned())
            .dropdown_caret(true)
            .disabled(self.busy || self.loading)
            .dropdown_menu(move |mut menu, _, _| {
                for (id, name) in &choices {
                    let owner = owner.clone();
                    let id = id.clone();
                    let key = key.clone();
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(id == value)
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |s, cx| s.choose(&key, &id, cx));
                            }),
                    );
                }
                menu.scrollable(true)
            })
            .into_any_element()
    }
    pub(super) fn config_view(&self, cx: &Context<Self>) -> Div {
        let models = self
            .models
            .iter()
            .map(|m| (m.id.clone(), m.name.clone()))
            .collect();
        let mut row = h_flex().flex_wrap().gap_2().child(self.selector(
            ("model", "模型"),
            (s(&self.config["config_values"], "model"), models),
            cx,
        ));
        if let Some(def) = crate::selector_data::definitions().get(&self.agent) {
            for option in &def.settings {
                if option.id == "model" {
                    continue;
                }
                row = row.child(
                    self.selector(
                        (&option.id, &option.label),
                        (
                            s(&self.config["config_values"], &option.id),
                            option
                                .options
                                .iter()
                                .map(|v| (v.id.clone(), v.name.clone()))
                                .collect(),
                        ),
                        cx,
                    ),
                );
            }
        }
        for option in self.model_behavior() {
            row = row.child(self.selector(
                (&option.id, &option.label),
                (
                    &option.current,
                    option.options.into_iter().map(|o| (o.id, o.name)).collect(),
                ),
                cx,
            ));
        }
        row
    }
    pub(super) fn model_behavior(&self) -> Vec<crate::selector_data::Setting> {
        let Some(definition) = crate::selector_data::definitions().get(&self.agent) else {
            return vec![];
        };
        let Some(model) = self
            .models
            .iter()
            .find(|m| m.id == s(&self.config["config_values"], "model"))
        else {
            return vec![];
        };
        let selection = crate::selector_data::Selection {
            values: serde_json::from_value(self.config["config_values"].clone())
                .unwrap_or_default(),
            ..Default::default()
        };
        model.behavior(definition, &selection)
    }
}

// 与主分支 automatic-agent-mode.ts 的无人值守任务模式保持一致。
fn automatic_mode<'a>(agent: &str, saved: Option<&'a str>) -> Option<&'a str> {
    match (agent, saved) {
        ("codex", Some("read-only")) => Some("read-only"),
        ("codex", _) => Some("agent"),
        ("claude_code" | "code_buddy" | "grok", Some("plan")) => Some("plan"),
        ("claude_code", Some("dontAsk")) => Some("dontAsk"),
        ("claude_code" | "code_buddy" | "grok" | "gemini", _) => Some("default"),
        ("open_code", _) => Some("build"),
        ("cline", _) => Some("act"),
        ("open_claw" | "hermes" | "kimi_code", _) => Some("default"),
        ("pi", _) => Some("medium"),
        _ => None,
    }
}
