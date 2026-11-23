use super::*;
impl Field {
    pub(super) fn new(i: usize, spec: Spec, w: &mut Window, cx: &mut Context<Question>) -> Self {
        let placeholder = spec
            .ui
            .as_ref()
            .and_then(|u| u.placeholder.clone())
            .unwrap_or_else(|| "输入你的回答…".into());
        let defaults = spec
            .input
            .as_ref()
            .filter(|_| !spec.secret)
            .map(|v| v.default_values.clone())
            .unwrap_or_default();
        let (chosen, other): (Vec<_>, Vec<_>) = defaults
            .into_iter()
            .partition(|key| spec.options.iter().any(|o| o.label == *key));
        let initial = other.concat();
        let extra = !initial.is_empty();
        let editor = if matches!(spec.control(), "textarea" | "radio" | "checkbox") {
            let input = cx.new(|cx| TextareaState::new(w, cx).placeholder(placeholder));
            input.update(cx, |f, cx| f.set_value(initial.clone(), w, cx));
            Self::watch(&input, i, w, cx);
            Editor::Long(input)
        } else {
            let input = cx.new(|cx| {
                InputState::new(w, cx)
                    .placeholder(placeholder)
                    .masked(spec.control() == "password")
            });
            input.update(cx, |f, cx| f.set_value(initial.clone(), w, cx));
            Self::watch(&input, i, w, cx);
            Editor::Short(input)
        };
        let query = (spec.control() == "combobox").then(|| {
            let q = cx.new(|cx| InputState::new(w, cx).placeholder("搜索选项…"));
            cx.subscribe(&q, |_, _, _: &InputEvent, cx| cx.notify())
                .detach();
            q
        });
        let mut field = Self {
            spec,
            editor,
            chosen,
            extra,
            error: None,
            repeating: vec![],
            show_choices: false,
            query,
            revealed: false,
        };
        if field.spec.control() == "repeat" {
            for values in serde_json::from_str::<Vec<BTreeMap<String, String>>>(&initial)
                .unwrap_or_default()
                .into_iter()
                .take(MAX_ROWS)
            {
                field.add_row(&values, w, cx);
            }
        }
        field
    }
    fn watch<T: EventEmitter<InputEvent> + 'static>(
        input: &Entity<T>,
        i: usize,
        w: &mut Window,
        cx: &mut Context<Question>,
    ) {
        cx.subscribe_in(input, w, move |q, _, e, _, cx| {
            if matches!(e, InputEvent::Change) {
                if let Some(f) = q.fields.get_mut(i) {
                    f.error = None;
                    if !f.spec.multi_select && !f.value(cx).is_empty() {
                        f.chosen.clear();
                    }
                }
                cx.notify();
            }
        })
        .detach();
    }
    pub(super) fn value(&self, cx: &App) -> String {
        match &self.editor {
            Editor::Short(f) => f.read(cx).value().to_string(),
            Editor::Long(f) => f.read(cx).value().to_string(),
        }
    }
    pub(super) fn set_value(&self, value: String, w: &mut Window, cx: &mut App) {
        match &self.editor {
            Editor::Short(f) => f.update(cx, |e, cx| e.set_value(value, w, cx)),
            Editor::Long(f) => f.update(cx, |e, cx| e.set_value(value, w, cx)),
        }
    }
    pub(super) fn add_row(
        &mut self,
        values: &BTreeMap<String, String>,
        w: &mut Window,
        cx: &mut Context<Question>,
    ) {
        let Some(ui) = &self.spec.ui else { return };
        if self.repeating.len() >= ui.max_rows.unwrap_or(MAX_ROWS).min(MAX_ROWS) {
            return;
        }
        let row = ui
            .columns
            .iter()
            .map(|col| {
                let f = cx.new(|cx| {
                    InputState::new(w, cx).placeholder(col.placeholder.clone().unwrap_or_default())
                });
                if let Some(value) = values.get(&col.id) {
                    f.update(cx, |f, cx| f.set_value(value.clone(), w, cx));
                }
                let key = self.spec.id.clone();
                cx.subscribe(&f, move |s, _, _: &InputEvent, cx| {
                    if let Some(f) = s.fields.iter_mut().find(|f| f.spec.id == key) {
                        f.error = None;
                    }
                    cx.notify();
                })
                .detach();
                (col.id.clone(), f)
            })
            .collect();
        self.repeating.push(row);
        self.error = None;
    }
}
