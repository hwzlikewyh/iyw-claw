use super::*;
use crate::selector_data::{Model, OptionItem, Selection, Setting};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
#[path="settings_delegation_reconcile.rs"] mod reconcile;

impl General {
    pub(super) fn load_default_models(&mut self, cx: &mut Context<Self>) {
        let agent = self.selected_agent.clone();
        if agent.is_empty(){return;}
        if self.controls.catalogs.contains_key(&agent){self.reconcile_defaults(cx);return;}
        self.controls
            .catalogs
            .entry(agent.clone())
            .or_default()
            .loading = true;
        let api = self.api.clone();
        cx.spawn(async move |page, cx| {
            let key = agent.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let value = api.call("iyw_account_list_models", json!({"agentType":key}))?;
                    Model::parse(&value)
                })
                .await;
            let _ = page.update(cx, |s, cx| {
                let catalog = s.controls.catalogs.entry(agent).or_default();
                catalog.loading = false;
                match result {
                    Ok(models) => catalog.models = models,
                    Err(error) => catalog.error = Some(error),
                }
                s.reconcile_defaults(cx);
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn default_selection(&self) -> Selection {
        let current = &self.delegation["agent_defaults"][&self.selected_agent];
        Selection {
            mode: current["mode_id"].as_str().map(str::to_owned),
            values: serde_json::from_value(current["config_values"].clone()).unwrap_or_default(),
            ..Default::default()
        }
    }
    pub(super) fn default_settings(&self) -> Vec<Setting> {
        let scope = (self.selected_agent.clone(), None);
        let mut selected = self.default_selection();
        let models = self
            .controls
            .catalogs
            .get(&self.selected_agent)
            .map(|c| c.models.as_slice())
            .unwrap_or_default();
        if !selected.values.contains_key("model") {
            if let Some(model) = models.first() {
                selected.values.insert("model".into(), model.id.clone());
            }
        }
        let mut settings = self.controls.settings(&scope, &selected);
        if !models.is_empty() {
            settings.insert(
                usize::from(settings.first().is_some_and(|s| s.id == "mode")),
                Setting {
                    id: "model".into(),
                    label: "模型".into(),
                    current: selected.values.get("model").cloned().unwrap_or_default(),
                    options: models
                        .iter()
                        .map(|m| OptionItem {
                            id: m.id.clone(),
                            name: m.name.clone(),
                            description: None,
                        })
                        .collect(),
                },
            );
        }
        settings
    }
    fn update_default(&mut self, (key, value): (String, String), cx: &mut Context<Self>) {
        let mut selected = self.default_selection();
        if key == "mode" {
            selected.mode = (!value.is_empty()).then_some(value);
        } else if value.is_empty() {
            selected.values.remove(&key);
        } else {
            selected.values.insert(key, value);
        }
        if self.delegation["agent_defaults"].is_null() {
            self.delegation["agent_defaults"] = json!({});
        }
        if selected.mode.is_none() && selected.values.is_empty() {
            if let Some(map) = self.delegation["agent_defaults"].as_object_mut() {
                map.remove(&self.selected_agent);
            }
        } else {
            self.delegation["agent_defaults"][&self.selected_agent] =
                json!({"mode_id":selected.mode,"config_values":selected.values});
        }
        cx.notify();
    }
    pub(super) fn defaults_view(&self, disabled: bool, cx: &Context<Self>) -> Div {
        let c=Colors::get(cx);
        let tabs=h_flex().flex_wrap().gap_1().border_b_1().border_color(c.border).pb_2().children(self.agents.iter().map(|agent|{
            let key=agent.agent_type.clone();let active=self.selected_agent==key;
            gpui_kit::base::Button::new(SharedString::from(format!("default-agent-{key}"))).accessibility_label(crate::session_manager::builtin_name(&key).unwrap_or(&agent.name).to_owned())
                .disabled(disabled).px_3().py_1().border_b_2().border_color(if active{c.primary}else{transparent_black()})
                .text_xs().line_height(rems(1.)).font_weight(FontWeight::MEDIUM).text_color(if active{c.foreground}else{c.muted_fg})
                .child(crate::session_manager::builtin_name(&key).unwrap_or(&agent.name).to_owned())
                .on_click(cx.listener(move|s,_,_,cx|{s.selected_agent=key.clone();s.load_default_models(cx);cx.notify();}))
        }));
        let selected = self.default_selection();
        let mut body=v_flex().gap_3().child(form::status("多智能体协同在为委托调用启动子智能体时使用这些覆盖项。下方选项通过实时探测获取，所选即所用。",false,cx).text_xs().line_height(rems(1.25))).child(tabs);
        let mut options_body=v_flex().gap_4().min_h(px(120.)).border_1().border_color(c.border).bg(c.panel.opacity(0.5)).p_3();
        if self.agents.is_empty() {
            return body.child(form::status("没有已安装且已启用的 Agent，请先在 Agent 设置中完成安装。", false, cx).p_3());
        }
        for setting in self.default_settings() {
            let explicit = if setting.id == "mode" {
                selected.mode.as_deref()
            } else {
                selected.values.get(&setting.id).map(String::as_str)
            };
            let default_name=setting.options.iter().find(|o|o.id==setting.current).map(|o|o.name.clone()).unwrap_or_else(||setting.current.clone());
            let default_label=if setting.id=="mode"{default_name.clone()}else{format!("默认（{default_name}）")};
            let label = explicit
                .and_then(|id| {
                    setting
                        .options
                        .iter()
                        .find(|o| o.id == id)
                        .map(|o| o.name.clone())
                })
                .or_else(|| explicit.map(str::to_owned))
                .unwrap_or_else(|| default_label.clone());
            let owner = cx.weak_entity();
            let key = setting.id.clone();
            let options = std::iter::once(OptionItem {
                id: String::new(),
                name: default_label,
                description: None,
            })
            .chain(setting.options)
            .collect::<Vec<_>>();
            let menu=form::select(SharedString::from(format!("default-option-{key}")),label,cx).h_8().w(rems(if key=="mode"{11.}else{14.}))
                .disabled(disabled)
                .dropdown_menu(move |mut menu, _, _| {
                    for option in &options {
                        let (owner, key, value) = (owner.clone(), key.clone(), option.id.clone());
                        menu = menu.item(PopupMenuItem::new(option.name.clone()).on_click(
                            move |_, _, cx| {
                                let _ = owner.update(cx, |s, cx| {
                                    s.update_default((key.clone(), value.clone()), cx)
                                });
                            },
                        ));
                    }
                    menu.max_h(px(300.)).scrollable(true)
                });
            options_body=options_body.child(h_flex().items_start().justify_between().gap_3()
                .child(v_flex().min_w_0().gap_0p5().child(div().text_sm().line_height(rems(1.25)).font_weight(FontWeight::MEDIUM).child(setting.label))
                    .child(form::status(&format!("智能体默认：{default_name}"),false,cx).text_xs().line_height(rems(1.))))
                .child(menu));

        }
        body=body.child(options_body);
        if let Some(catalog) = self.controls.catalogs.get(&self.selected_agent) {
            if catalog.loading {
                body = body.child(form::status("加载模型选项…", false, cx).p_3());
            }
            if let Some(error) = &catalog.error {
                body = body.child(form::status(error, true, cx).p_3()).child(
                    Button::new("retry-default-models")
                        .small()
                        .ghost()
                        .label("重试")
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.controls.catalogs.remove(&s.selected_agent);
                            s.load_default_models(cx);
                            cx.notify();
                        })),
                );
            }
        }
        body
    }
}
