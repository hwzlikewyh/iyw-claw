use super::*;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
#[path = "question_answer.rs"]
mod answer;
#[path = "question_content.rs"]
mod content;
#[path = "question_fields.rs"]
mod controls;
#[path = "question_date.rs"]
mod date;
#[path = "question_select.rs"]
mod selects;
#[path = "question_view.rs"]
mod view;
const MAX_CHARS: usize = 4096;
const MAX_ROWS: usize = 20;

#[derive(Clone, Deserialize)]
struct Spec {
    id: String,
    question: String,
    header: String,
    #[serde(default)]
    multi_select: bool,
    #[serde(default)]
    secret: bool,
    #[serde(default)]
    optional: bool,
    #[serde(default)]
    options: Vec<Choice>,
    input: Option<InputSpec>,
    ui: Option<Ui>,
}
#[derive(Clone, Deserialize)]
struct Choice {
    label: String,
    #[serde(default)]
    description: String,
}
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct InputSpec {
    schema: Value,
    values: HashMap<String, String>,
    default_values: Vec<String>,
    allow_other: bool,
}
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct Ui {
    control: Option<String>,
    layout: Option<String>,
    group: Option<String>,
    placeholder: Option<String>,
    when: Option<When>,
    not_before: Option<String>,
    columns: Vec<Column>,
    max_rows: Option<usize>,
}
#[derive(Clone, Deserialize)]
struct When {
    question_id: String,
    equals: String,
}
#[derive(Clone, Deserialize)]
struct Column {
    id: String,
    label: String,
    placeholder: Option<String>,
    #[serde(default)]
    required: bool,
}
enum Editor {
    Short(Entity<InputState>),
    Long(Entity<TextareaState>),
}
struct Field {
    spec: Spec,
    chosen: Vec<String>,
    editor: Editor,
    extra: bool,
    error: Option<&'static str>,
    repeating: Vec<BTreeMap<String, Entity<InputState>>>,
    show_choices: bool,
    query: Option<Entity<InputState>>,
    revealed: bool,
}
struct Question {
    owner: WeakEntity<Workspace>,
    connection: String,
    target:Option<crate::bot_groups::pending::Target>,
    id: String,
    fields: Vec<Field>,
    active: usize,
    steps: bool,
    deferred: bool,
    review: bool,
}
impl Workspace {
    pub(super) fn question_card(&self, (v,cards):(&Value,&Cards), w: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(id) = v["question_id"].as_str() else {
            return div();
        };
        let Some(conn) = cards.target.as_ref().map(|t|t.connection.clone()).or_else(||self.connection.clone()) else {
            return div();
        };
        let owner = cx.weak_entity();
        let key = SharedString::from(format!("ask:{conn}:{id}"));
        let entity = w.use_keyed_state(key, cx, |w, cx| {
            let specs: Vec<Spec> =
                serde_json::from_value(v["questions"].clone()).unwrap_or_default();
            let steps = specs
                .first()
                .and_then(|s| s.ui.as_ref()?.layout.as_deref())
                .map_or_else(
                    || !specs.iter().any(|s| s.input.is_some() || s.ui.is_some()),
                    |l| l == "steps",
                );
            let fields = specs
                .into_iter()
                .enumerate()
                .map(|(i, s)| Field::new(i, s, w, cx))
                .collect();
            Question {
                owner,
                connection: conn,
                target:cards.target.clone(),
                id: id.to_owned(),
                fields,
                active: 0,
                steps,
                deferred: false,
                review: false,
            }
        });
        div()
            .flex()
            .justify_center()
            .child(div().w_full().max_w(px(896.)).px_4().child(entity))
    }
}
impl Spec {
    fn control(&self) -> &str {
        if self.secret {
            return "password";
        }
        if let Some(s) = self.ui.as_ref().and_then(|x| x.control.as_deref()) {
            return s;
        }
        let schema = self.input.as_ref().map(|v| &v.schema);
        let kind = schema.and_then(|s| s["type"].as_str());
        if kind == Some("boolean") {
            return "switch";
        }
        if !self.options.is_empty() {
            return if self.multi_select {
                "checkbox"
            } else if self.options.len() >= 7 {
                "combobox"
            } else {
                "radio"
            };
        }
        if matches!(kind, Some("integer" | "number")) {
            return "number";
        }
        if schema.is_some_and(|s| s["format"] == "date") {
            return "date";
        }
        "textarea"
    }
}
#[path = "question_state.rs"]
mod state;
impl Question {
    fn flags(&self, cx: &App) -> (bool, bool) {
        self.owner
            .upgrade()
            .map(|o| {
                let s = o.read(cx);
                let cards=match &self.target{
                    Some(t)=>s.bots.cards.get(t),
                    None=>Some(&s.cards),
                };
                let Some(state)=cards.map(|c|&c.question) else{return (true,false)};
                (
                    self.target.is_none() && s.connection.as_deref() != Some(&self.connection)
                        || state.id(Kind::Question) != Some(&self.id)
                        || state.sending.is_some(),
                    state.failed,
                )
            })
            .unwrap_or((true, false))
    }
    fn choose(&mut self, i: usize, label: String, w: &mut Window, cx: &mut Context<Self>) {
        if self.flags(cx).0 {
            return;
        }
        let f = &mut self.fields[i];
        f.error = None;
        f.show_choices = false;
        if let Some(j) = f.chosen.iter().position(|k| *k == label) {
            f.chosen.remove(j);
        } else {
            if !f.spec.multi_select {
                f.chosen.clear();
            }
            f.chosen.push(label);
        }
        if !f.spec.multi_select {
            f.set_value(String::new(), w, cx);
        }
        cx.notify();
    }
    fn advance(&mut self, cx: &mut Context<Self>) {
        if self.flags(cx).0 {
            return;
        }
        let visible = self.visible(cx);
        let idx = self.active.min(visible.len().saturating_sub(1));
        let next = !self.review && self.steps && idx + 1 < visible.len();
        let Some(&current) = visible.get(idx) else {
            return;
        };
        for (n, &i) in visible.iter().enumerate() {
            if next
                && i != current
                && !self.fields[i]
                    .spec
                    .ui
                    .as_ref()
                    .and_then(|u| u.when.as_ref())
                    .is_some_and(|p| p.question_id == self.fields[current].spec.id)
            {
                continue;
            }
            if let Some(error) = self.check(i, &visible, cx) {
                self.fields[i].error = Some(error);
                self.active = n;
                self.review = false;
                cx.notify();
                return;
            }
        }
        if next {
            self.active = idx + 1;
        } else if visible.len() > 1 && !self.review {
            self.review = true;
        } else {
            self.submit(false, cx);
        }
        cx.notify();
    }
    fn submit(&self, declined: bool, cx: &mut Context<Self>) {
        if self.flags(cx).0 {
            return;
        }
        let answers: Vec<Value> = if declined {
            vec![]
        } else {
            self.visible(cx)
                .into_iter()
                .map(|i| {
                    let f = &self.fields[i];
                    json!({"questionId":f.spec.id,"labels":f.labels(cx)})
                })
                .collect()
        };
        let _ = self.owner.update(cx, |s, cx| {
            if self.target.is_some() || s.connection.as_deref() == Some(&self.connection) {
                s.send_reply(
                    (self.target.clone(),&self.id),
                    Reply::Question(json!({"answers":answers,"declined":declined})),
                    cx,
                );
            }
        });
        cx.notify();
    }
}
