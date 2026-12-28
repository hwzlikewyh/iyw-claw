use crate::choice_menu::ChoiceMenu;
use super::*;
use super::super::connector_tasks::Install;
use super::super::connector_setup::{Action, Setup};

#[derive(Default)]
pub(super) struct Connection {
    pub(super) option: Option<usize>,
    fields: Vec<Entity<InputState>>,
    pub(super) task: Option<Install>,
    pub(super) submitting: bool,
    pub(super) editing: bool,
    pub(super) error: Option<String>,
    submitted: Option<String>,
    pub(super) setup: Option<Entity<Setup>>,
}

impl Detail {
    pub(super) fn update_connector(&mut self, market: &Market) -> bool {
        let next = market.installs.latest.iter().find(|t| t.server_id == self.item.id);
        let installed = market.connector_ids.contains(&self.item.id);
        let changed = self.installed != installed;
        self.installed = installed;
        if self.connection.task.as_ref() == next { return changed || self.connection.option.is_none(); }
        self.connection.task = next.cloned();
        if let Some(task) = next.filter(|t| t.phase == "completed") {
            if self.connection.submitted.as_ref() == Some(&task.id) {
                self.connection.editing = false;
            }
        }
        true
    }

    pub(super) fn continue_setup(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.connection.editing || self.connection.setup.is_some() || self.form_busy() { return; }
        let Some(task) = self.connection.task.as_ref().filter(|task| task.phase == "completed") else { return };
        let submitted = self.connection.submitted.as_ref() == Some(&task.id);
        if !submitted && !self.installed { return; }
        let Some(modal) = self.modal.as_ref().and_then(|modal| modal.upgrade()) else { return };
        if modal.read(cx).is_closing() { return; }
        let option = match &task.option_id {
            Some(id) => self.options().iter().find(|option| option["id"] == *id),
            None => self.option(),
        };
        let mode = option.and_then(|v| v["spec"]["iyw_install"]["auth_mode"].as_str());
        let browser = match mode {
            Some("oauth") => true,
            Some("cli") => false,
            _ => return,
        };
        let Some(market) = self.market.upgrade() else { return };
        let Some(owner) = market.read(cx).owner.upgrade() else { return };
        if !owner.read(cx).home.account.profile.logged_in { return; }
        self.connection.submitted = None;
        self.installed = true;
        let request = (self.market.clone(), market.read(cx).api.clone(), modal.downgrade());
        let config = (self.item.id.clone(), Some(self.item.name.clone()), browser);
        let form = cx.new(|_| Setup::new(request, config));
        cx.subscribe_in(&form, w, |s, _, action: &Action, w, cx| match action {
            Action::Manage => s.proceed(false, w, cx),
            Action::Configure => s.reconfigure(w, cx),
        }).detach();
        modal.update(cx, |s, cx| {
            s.set_layout(DialogLayout::SkillInventory, cx);
            s.focus(w, cx);
        });
        form.update(cx, |s, cx| s.start((&owner, submitted), w, cx));
        self.connection.setup = Some(form);
        cx.notify();
    }

    fn reconfigure(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.connection.setup = None;
        self.connection.editing = true;
        if let Some(modal) = self.modal.as_ref().and_then(|modal| modal.upgrade()) {
            modal.update(cx, |s, cx| s.set_layout(DialogLayout::Standard, cx));
        }
        self.focus.focus(w, cx);
        cx.notify();
    }

    pub(super) fn options(&self) -> &[Value] {
        self.data.as_ref().and_then(|v| v["install_options"].as_array()).map(Vec::as_slice).unwrap_or_default()
    }

    pub(super) fn option(&self) -> Option<&Value> {
        self.connection.option.and_then(|i| self.options().get(i))
    }

    pub(super) fn form_busy(&self) -> bool {
        self.connection.submitting || self.connection.task.as_ref().is_some_and(Install::active)
    }

    pub(super) fn init_connection(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.connection.option.is_some() || self.options().is_empty() { return; }
        let Some(market) = self.market.upgrade() else { return };
        let page = market.read(cx);
        if !page.installs.loaded && page.installs.error.is_none() { return; }
        self.connection.task = page.installs.latest.iter().find(|t| t.server_id == self.item.id).cloned();
        let preferred = self.connection.task.as_ref().and_then(|t| t.option_id.as_deref());
        let default = self.data.as_ref().and_then(|d| d["default_option_id"].as_str());
        let find = |id: &str| self.options().iter().position(|o| o["id"] == id);
        let index = preferred.and_then(find).or_else(|| default.and_then(find)).unwrap_or_default();
        self.choose_option(index, w, cx);
        let view = cx.weak_entity();
        w.defer(cx, move |w, cx| {
            let _ = view.update(cx, |s, cx| s.continue_setup(w, cx));
        });
    }

    fn choose_option(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(option) = self.options().get(index) else { return };
        let fields = option["parameters"].as_array().into_iter().flatten().map(|field| {
            let masked = field["secret"] == true;
            let placeholder = hint(field);
            cx.new(|cx| InputState::new(w, cx).masked(masked).placeholder(placeholder))
        }).collect();
        self.connection.fields = fields;
        self.connection.option = Some(index);
        self.connection.error = None;
    }

    pub(super) fn connection_picker(&self, cx: &Context<Self>) -> AnyElement {
        let labels: Vec<_> = self.options().iter().map(|o| o["label"].as_str().unwrap_or("接入方式").to_owned()).collect();
        let selected = self.connection.option;
        let label = selected.and_then(|i| labels.get(i)).cloned().unwrap_or_default();
        let owner = cx.weak_entity();
        Button::new("connector-option").outline().rounded(px(8.)).h_10().w_full().px_2()
            .justify_between().dropdown_caret(true).label(label).accessibility_label("接入方式")
            .disabled(self.form_busy()).choices("接入方式", move |menu| {
                for (index, label) in labels.iter().enumerate() {
                    let owner = owner.clone();
                    menu.option(label.clone(), selected == Some(index), move |w, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            if !s.form_busy() && s.connection.option != Some(index) {
                                s.choose_option(index, w, cx);
                                cx.notify();
                            }
                        });
                    });
                }
            }).into_any_element()
    }

    pub(super) fn parameter_fields(&self, cx: &Context<Self>) -> Vec<Div> {
        let Some(option) = self.option() else { return vec![] };
        let mut views = Vec::new();
        for (i, input) in self.connection.fields.iter().enumerate() {
            let spec = &option["parameters"][i];
            let name = spec["label"].as_str().unwrap_or("参数").to_owned();
            let label = if spec["required"] == true { format!("{name} *") } else { name.clone() };
            let choices = choices(spec);
            let field = if choices.is_empty() || spec["secret"] == true {
                Input::new(input).aria_label(name).rounded_full().h_9().disabled(self.form_busy()).into_any_element()
            } else {
                self.parameter_picker((i, name), (input, choices, hint(spec)), cx)
            };
            views.push(v_flex().min_w_0().flex_shrink_0().gap_1p5().child(label).child(field)
                .when_some(spec["description"].as_str(), |v, text| v.child(div().text_xs()
                    .text_color(Colors::get(cx).muted_fg).child(text.to_owned()))));
        }
        views
    }

    fn parameter_picker(&self, (index, name): (usize, String), (field, mut entries, hint): (&Entity<InputState>, Vec<String>, String),
        cx: &Context<Self>) -> AnyElement {
        let current = field.read(cx).value().to_string();
        let hint = if hint.is_empty() { "—".to_owned() } else { hint };
        let label = if current.is_empty() { hint.clone() } else { current.clone() };
        let owner = cx.weak_entity();
        let input = field.downgrade();
        entries.insert(0, String::new());
        Button::new(("connector-field", index)).outline().h_10().rounded(px(8.)).w_full().px_2()
            .justify_between().label(label).accessibility_label(name.clone()).disabled(self.form_busy())
            .dropdown_caret(true).choices(name, move |menu| {
                for value in &entries {
                    let title = if value.is_empty() { &hint } else { value };
                    let (owner, input, choice) = (owner.clone(), input.clone(), value.clone());
                    menu.option(title.clone(), *value == current, move |w, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            if s.form_busy() { return; }
                            let _ = input.update(cx, |f,cx| f.set_value(choice.clone(), w, cx));
                            cx.notify();
                        });
                    });
                }
            }).into_any_element()
    }

    fn parameters(&self, option: &Value, cx: &App) -> Result<Value, String> {
        let mut values = json!({});
        for (i, field) in self.connection.fields.iter().enumerate() {
            let spec = &option["parameters"][i];
            let key = spec["key"].as_str().ok_or("参数标识不可用。")?;
            let label = spec["label"].as_str().unwrap_or(key);
            let raw = field.read(cx).value();
            if raw.is_empty() {
                if spec["required"] == true && spec["default_value"].is_null() {
                    return Err(format!("请填写{label}。"));
                }
                continue;
            }
            let invalid = || format!("请检查{label}的值及参数类型。");
            let value = parse(&raw, spec["kind"].as_str().unwrap_or_default()).ok_or_else(invalid)?;
            let allowed = choices(spec);
            if !allowed.is_empty() && !allowed.contains(&display(&value)) { return Err(invalid()); }
            values[key] = value;
        }
        Ok(values)
    }

    pub(super) fn submit_connector(&mut self, cancel: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.connection.submitting || self.modal.as_ref().and_then(|v| v.upgrade()).is_none_or(|m| m.read(cx).is_closing()) { return; }
        let Some(market) = self.market.upgrade() else { return };
        let (command, params) = if cancel {
            let Some(task) = self.connection.task.as_ref().filter(|t| t.active() && t.cancellable) else { return };
            ("mcp_market_install_cancel", json!({"taskId":task.id}))
        } else {
            if self.form_busy() { return; }
            let Some(option) = self.option() else { return };
            let values = match self.parameters(option, cx) {
                Ok(values) => values,
                Err(message) => { self.connection.error = Some(message); cx.notify(); return; }
            };
            ("mcp_market_install_begin", json!({"input":{
                "providerId":self.item.source.trim_start_matches("provider:"), "serverId":self.item.id,
                "optionId":option["id"], "protocol":option["protocol"], "parameterValues":values
            }}))
        };
        self.connection.submitting = true;
        self.connection.error = None;
        let api = market.read(cx).api.clone();
        let server = self.item.id.clone();
        let weak = market.downgrade();
        cx.spawn_in(w, async move |detail, cx| {
            let result = cx.background_executor().spawn(async move {
                api.require_account()?;
                let task: Install = api.call(command, params)?;
                if task.server_id != server { return Err("安装任务与连接器不匹配。".into()); }
                Ok(task)
            }).await;
            if let Ok(task) = &result {
                let _ = weak.update(cx, |s, cx| s.update_task(task.clone(), cx));
            }
            let _ = detail.update_in(cx, |s, w, cx| s.accept_install(result, w, cx));
        }).detach();
        cx.notify();
    }

    fn accept_install(&mut self, result: Result<Install, String>, w: &mut Window, cx: &mut Context<Self>) {
        self.connection.submitting = false;
        match result {
            Ok(task) => {
                self.connection.submitted = Some(task.id.clone());
                self.connection.task = Some(task);
                self.connection.editing = false;
                for input in &self.connection.fields {
                    input.update(cx, |field, cx| field.set_value("", w, cx));
                }
                self.continue_setup(w, cx);
            }
            Err(error) => {
                eprintln!("连接器安装任务未确认");
                self.connection.error = Some(crate::request_error::sanitize(&error));
            }
        }
        cx.notify();
    }
}

fn display(value: &Value) -> String {
    value.as_str().map(str::to_owned).unwrap_or_else(||value.to_string())
}

fn hint(spec: &Value) -> String {
    spec["placeholder"].as_str().map(str::to_owned).unwrap_or_else(|| {
        if spec["default_value"].is_null() || spec["secret"] == true { String::new() } else { display(&spec["default_value"]) }
    })
}

fn choices(spec: &Value) -> Vec<String> {
    let values: Vec<_> = spec["enum_values"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    if values.is_empty() && spec["kind"] == "boolean" { vec!["true".into(), "false".into()] } else { values }
}

fn parse(raw: &str, kind: &str) -> Option<Value> {
    const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.;
    match kind {
        "json" => serde_json::from_str(raw).ok(),
        "boolean" => raw.parse::<bool>().ok().map(Value::Bool),
        "number" | "integer" => {
            let number = raw.trim().parse::<f64>().ok().filter(|n| n.is_finite())?;
            if kind == "integer" && (number.fract() != 0. || number.abs() > MAX_SAFE_INTEGER) { return None; }
            if number.fract() == 0. && number.abs() <= MAX_SAFE_INTEGER { Some(json!(number as i64)) } else { Some(json!(number)) }
        }
        _ => Some(Value::String(raw.into())),
    }
}
