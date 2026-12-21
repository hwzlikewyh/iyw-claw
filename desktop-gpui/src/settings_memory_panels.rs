use super::*;
#[path="settings_memory_candidate_data.rs"]mod candidate_data;
use candidate_data::read_candidates;
use gpui_kit::component::checkbox::Checkbox;
#[path = "settings_memory_authority.rs"]
mod authority;
#[path = "settings_memory_candidates.rs"]
mod candidates;
#[path = "settings_memory_diagnostics.rs"]
mod diagnostics;
#[path = "settings_memory_effectiveness.rs"]
mod effectiveness;
#[path = "settings_memory_governance.rs"]
mod governance;
#[path = "settings_memory_learning.rs"]
mod learning;
#[path = "settings_memory_maintenance.rs"]
mod maintenance;
#[path = "settings_memory_reconcile.rs"]
mod reconcile;
#[path = "settings_memory_semantic.rs"]
mod semantic;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Candidates,
    Diagnostics,
    Semantic,
    Authority,
    Learning,
    Reconciliation,
    Governance,
    Effectiveness,
    Maintenance,
}
impl Kind {
    pub(super) const ALL: [Self; 9] = [
        Self::Candidates,
        Self::Diagnostics,
        Self::Semantic,
        Self::Authority,
        Self::Learning,
        Self::Reconciliation,
        Self::Governance,
        Self::Effectiveness,
        Self::Maintenance,
    ];
    fn command(self) -> &'static str {
        match self {
            Self::Candidates => "list_user_memory_candidates",
            Self::Diagnostics => "get_user_memory_harvest_status",
            Self::Semantic => "preview_user_memory_semantic",
            Self::Authority => "get_user_memory_authority",
            Self::Learning => "get_user_memory_learning",
            Self::Reconciliation => "get_user_memory_reconciliation",
            Self::Governance => "preview_memory_governance",
            Self::Effectiveness => "get_memory_effectiveness",
            Self::Maintenance => "get_user_memory_maintenance",
        }
    }
}
pub(super) struct Panel {
    api: Service,
    owner: WeakEntity<Memory>,
    kind: Kind,
    data: Value,
    busy: bool,
    error: Option<String>,
    message: String,
    expanded: bool,
    history: bool,
    selected: std::collections::BTreeSet<String>,
    acknowledged: bool,
    source: String,
    query: Entity<InputState>,
    generation: u64,
    poll: Option<Task<()>>,
}
impl Panel {
    pub(super) fn new(
        api: Service,
        owner: WeakEntity<Memory>,
        kind: Kind,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new(w, cx).placeholder(label(&["semantic", "query"])));
        cx.subscribe_in(&query, w, |s, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) && s.kind == Kind::Semantic {
                s.data = Value::Null;
                s.error = None;
                cx.notify();
            }
            if matches!(event, InputEvent::PressEnter { .. }) && s.kind == Kind::Semantic {
                s.search(cx);
            }
        })
        .detach();
        let mut s = Self {
            api,
            owner,
            kind,
            data: Value::Null,
            busy: false,
            error: None,
            message: String::new(),
            expanded: false,
            history: false,
            selected: Default::default(),
            acknowledged: false,
            source: String::new(),
            query,
            generation: 0,
            poll: None,
        };
        if kind == Kind::Maintenance {
            s.poll = Some(cx.spawn(async move |view, cx| loop {
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
                if view.update(cx, |s, cx| s.load(cx)).is_err() {
                    break;
                }
            }));
        }
        if kind != Kind::Semantic {
            s.load(cx);
        }
        s
    }
    pub(super) fn load(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        self.generation += 1;
        let (api, kind, generation) = (self.api.clone(), self.kind, self.generation);
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if kind == Kind::Candidates {
                        read_candidates(&api)
                    } else {
                        api.call::<Value>(kind.command(), json!({}))
                    }
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                s.busy = false;
                match result {
                    Ok(value) => s.apply(value),
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn apply(&mut self, value: Value) {
        if self.kind == Kind::Governance {
            self.selected = value["recommendations"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v["id"].as_str().map(str::to_owned))
                .collect();
            self.acknowledged = false;
        }
        if self.kind == Kind::Reconciliation {
            self.source.clear();
            self.acknowledged = false;
        }
        self.data = value;
    }
    fn operate(
        &mut self,
        (command, input): (&'static str, Value),
        notify_parent: bool,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>(command, input) })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(_) => {
                        s.message = label(&["saved"]);
                        s.load(cx);
                        if notify_parent {
                            changed(&s.owner, cx);
                        }
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn locked(&self, cx: &App) -> bool {
        self.busy || locked(&self.owner, cx)
    }
    fn refresh_button(&self, namespace: &str, cx: &Context<Self>) -> Button {
        Button::new("memory-panel-refresh")
            .ghost()
            .size_9()
            .rounded(px(26.))
            .icon(IconName::RefreshCw)
            .accessibility_label(label(&[namespace, "refresh"]))
            .tooltip(label(&[namespace, "refresh"]))
            .disabled(self.busy)
            .on_click(cx.listener(|s, _, _, cx| s.load(cx)))
    }
}
impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.kind {
            Kind::Candidates => self.candidates_view(cx),
            Kind::Diagnostics => self.diagnostics_view(cx),
            Kind::Semantic => self.semantic_view(cx),
            Kind::Authority => self.authority_view(cx),
            Kind::Learning => self.learning_view(cx),
            Kind::Reconciliation => self.reconciliation_view(w, cx),
            Kind::Governance => self.governance_view(cx),
            Kind::Effectiveness => self.effectiveness_view(cx),
            Kind::Maintenance => self.maintenance_view(w, cx),
        };
        v_flex().gap_2().child(body).children(
            self.error
                .as_ref()
                .map(|e| form::status(e, true, cx).text_xs().line_height(rems(1.25))),
        )
    }
}
fn heading(title: &str, icon: Option<IconName>, actions: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .justify_between()
        .gap_3()
        .child(
            h_flex()
                .gap_2()
                .children(icon.map(|icon| {
                    Icon::from(icon)
                        .size_4()
                        .text_color(Colors::get(cx).muted_fg)
                }))
                .child(
                    div()
                        .text_sm()
                        .line_height(rems(1.25))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.to_owned()),
                ),
        )
        .child(actions)
}
fn section(cx: &App) -> Div {
    v_flex()
        .gap_3()
        .border_b_1()
        .border_color(Colors::get(cx).border)
        .py_4()
}
fn value(data: &Value, key: &str) -> String {
    match &data[key] {
        Value::String(value) => value.clone(),
        Value::Null => "—".into(),
        value => value.to_string(),
    }
}
