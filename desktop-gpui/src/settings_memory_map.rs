use super::*;

const TRAIL_LIMIT: usize = 12;
const FACETS: [&str; 5] = ["all", "preferences", "global", "workspace", "generated"];
#[derive(Default)]
pub(super) struct Explorer {
    counts: [usize; FACETS.len()],
    facet: usize,
    pub(super) trail: Vec<Value>,
    pub(super) selected: Option<Value>,
    pub(super) error: Option<String>,
    pub(super) evidence: Option<Result<map_evidence::Evidence, String>>,
    pub(super) choices_scroll: ScrollHandle,
    pub(super) content_scroll: ScrollHandle,
    pub(super) related_scroll: ScrollHandle,
    graph_task: Option<Task<()>>,
    pub(super) evidence_task: Option<Task<()>>,
    pub(super) result: Value,
    pub(super) revision: u64,
}
impl Explorer {
    pub(super) fn new_page(&mut self) {
        self.facet = 0;
        self.reset();
    }
    pub(super) fn index(&mut self, data: &Value) {
        let rows = data["entries"].as_array().map(Vec::as_slice).unwrap_or_default();
        self.counts = std::array::from_fn(|i| rows.iter().filter(|e| matches_facet(e, i)).count());
    }
    pub(super) fn reset(&mut self) {
        self.trail.clear();
        self.choices_scroll = Default::default();
        self.selected = None;
        self.clear_focus();
    }
    fn clear_focus(&mut self) {
        self.revision += 1;
        self.result = Value::Null;
        self.error = None;
        self.evidence = None;
        self.graph_task.take();
        self.evidence_task.take();
        self.content_scroll = Default::default();
        self.related_scroll = Default::default();
    }

    pub(super) fn matches(&self, entry: &Value) -> bool {
        matches_facet(entry, self.facet)
    }
}
fn matches_facet(entry: &Value, index: usize) -> bool {
    match index {
        1 => {
            let text = entry["content"].as_str().unwrap_or("").to_lowercase();
            [
                "偏好", "喜欢", "讨厌", "习惯", "倾向", "默认", "不要", "希望", "请用", "优先", "风格",
            ]
            .iter()
            .any(|word| text.contains(word))
                || text.split(|c: char| !c.is_alphanumeric()).any(|w| {
                    w.starts_with("prefer")
                        || matches!(
                            w,
                            "like"
                                | "likes"
                                | "dislike"
                                | "dislikes"
                                | "avoid"
                                | "always"
                                | "never"
                                | "default"
                                | "style"
                        )
                })
        }
        2 => entry["scopeType"] == "global",
        3 => entry["scopeType"] == "workspace",
        4 => entry["generated"] == true,
        _ => true,
    }
}

impl Entries {
    pub(super) fn facets(&self, cx: &Context<Self>) -> Div {
        let disabled = self.editing() || locked(&self.owner, cx);
        let mut bar = h_flex().flex_wrap().gap_1();
        for (i, title) in FACETS.iter().enumerate() {
            let title = label(&["overview", title]);
            let n = self.map.counts[i];
            let selected = self.map.facet == i;
            if n == 0 && !selected {
                continue;
            }
            bar = bar.child(
                Button::new(("memory-filter", i))
                    .h_8()
                    .px_3()
                    .rounded_full()
                    .toggled(selected)
                    .when(selected, |b| b.secondary())
                    .when(!selected, |b| b.ghost())
                    .accessibility_label(format!("{title} {n}"))
                    .child(
                        h_flex().gap_1().text_sm().child(title).child(
                            div()
                                .text_xs()
                                .text_color(Colors::get(cx).muted_fg)
                                .child(n.to_string()),
                        ),
                    )
                    .disabled(disabled || n == 0)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if s.map.facet != i {
                            s.map.facet = i;
                            s.reset_graph(s.in_map(cx), cx);
                        }
                    })),
            );
        }
        let hint = if self.map.facet == 1 {
            "heuristic"
        } else {
            "filter"
        };
        v_flex()
            .gap_1()
            .child(bar)
            .child(form::status(&label(&["overview", hint]), false, cx).text_xs())
    }

    pub(super) fn in_map(&self, cx: &App) -> bool {
        self.owner
            .upgrade()
            .is_some_and(|o| o.read(cx).mode == documents::Mode::Map)
    }

    fn first(&self) -> Option<&Value> {
        self.data["entries"]
            .as_array()?
            .iter()
            .find(|e| self.map.matches(e))
    }

    pub(super) fn select_first(&mut self, cx: &mut Context<Self>) {
        if let Some(entry) = self.first().cloned() {
            self.select_entry(entry, cx);
        }
    }

    pub(super) fn select_entry(&mut self, entry: Value, cx: &mut Context<Self>) {
        let same = self.map.selected.as_ref().is_some_and(|n| {
            n["id"] == entry["id"] && n["document"].as_str().unwrap_or(self.document) == self.document
        });
        self.map.trail.clear();
        if self.first().is_some_and(|first| first["id"] != entry["id"]) {
            self.map.trail.push(entry.clone());
        }
        if same {
            cx.notify();
        } else {
            self.show_node(entry, cx);
        }
    }

    pub(super) fn follow_node(&mut self, node: Value, cx: &mut Context<Self>) {
        if self.map.trail.len() == TRAIL_LIMIT {
            self.map.trail.remove(0);
        }
        self.map.trail.push(node.clone());
        self.show_node(node, cx);
    }

    pub(super) fn back(&mut self, cx: &mut Context<Self>) {
        self.map.trail.pop();
        if let Some(entry) = self.map.trail.last().or_else(|| self.first()).cloned() {
            self.show_node(entry, cx);
        }
    }

    pub(super) fn retry_node(&mut self, cx: &mut Context<Self>) {
        if let Some(node) = self.map.selected.clone() {
            self.show_node(node, cx);
        }
    }

    pub(super) fn focus_entry(&self) -> Option<&Value> {
        let focus = &self.map.result["focus"];
        if focus.is_object() {
            Some(focus)
        } else {
            let node = self.map.selected.as_ref()?;
            let doc = node["document"].as_str().unwrap_or(self.document);
            if doc != self.document {
                return None;
            }
            self.data["entries"]
                .as_array()?
                .iter()
                .find(|e| e["id"] == node["id"])
        }
    }

    fn show_node(&mut self, node: Value, cx: &mut Context<Self>) {
        let Some(id) = node["id"].as_str().filter(|s| !s.is_empty()).map(str::to_owned) else {
            return;
        };
        let doc = node["document"].as_str().unwrap_or(self.document);
        let request = json!({"request":{"operation":"graph","document":doc,"id":id}});
        self.map.clear_focus();
        self.map.selected = Some(node);
        let seq = self.map.revision;
        self.refresh_evidence(cx);
        let api = self.api.clone();
        self.map.graph_task = Some(cx.spawn(async move |view, cx| {
            let result = api
                .read_async::<Value>(cx.background_executor(), "account_memory", request)
                .await;
            let _ = view.update(cx, |s, cx| {
                if s.map.revision != seq {
                    return;
                }
                match result {
                    Ok(data) if data["id"] == id && data["focus"]["id"] == id => {
                        s.map.result = data;
                        if s.map.result["focus"]["cloudOnly"] == true {
                            s.map.evidence = None;
                            s.map.evidence_task.take();
                        } else if s.map.evidence.is_none() && s.map.evidence_task.is_none() {
                            s.refresh_evidence(cx);
                        }
                    }
                    Ok(_) => s.map.error = Some(label(&["map", "unavailable"])),
                    Err(e) => s.map.error = Some(e),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
