use super::*;

const TRAIL_LIMIT: usize = 12;
const FACETS: [&str; 5] = ["all", "preferences", "global", "workspace", "generated"];
#[derive(Default)]
pub(super) struct Explorer {
    counts: [usize; FACETS.len()],
    facet: usize,
    trail: Vec<Value>,
    result: Value,
    revision: u64,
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
        self.result = Value::Null;
        self.revision += 1;
    }
    pub(super) fn matches(&self, entry: &Value) -> bool {
        matches_facet(entry, self.facet)
    }
}
fn matches_facet(entry: &Value, index: usize) -> bool {
    match index {
        1 => {
            let text = entry["content"].as_str().unwrap_or("").to_lowercase();
            ["偏好", "喜欢", "讨厌", "习惯", "倾向", "默认", "不要", "希望", "请用", "优先", "风格"]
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
                    .px_2()
                    .when(selected, |b| b.secondary())
                    .when(!selected, |b| b.ghost())
                    .label(format!("{title} {n}"))
                    .disabled(disabled || n == 0)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.map.facet = i;
                        s.map.reset();
                        cx.notify()
                    })),
            );
        }
        v_flex().gap_1().child(bar).child(
            form::status(&label(&["overview", if self.map.facet == 1 { "heuristic" } else { "filter" }]), false, cx)
                .text_xs(),
        )
    }

    pub(super) fn retry_node(&mut self, cx: &mut Context<Self>) {
        if let Some(node) = self.map.trail.pop() {
            self.select_node(node, cx);
        }
    }
    pub(super) fn select_node(&mut self, node: Value, cx: &mut Context<Self>) {
        let doc = node["document"].as_str().unwrap_or(self.document);
        let request = json!({"request":{"operation":"graph","document":doc,"id":node["id"]}});
        self.map.revision += 1;
        let seq = self.map.revision;
        self.map.result = Value::Null;
        if self.map.trail.len() == TRAIL_LIMIT {
            self.map.trail.remove(0);
        }
        self.map.trail.push(node);
        let task = self.api.read_async::<Value>(cx.background_executor(), "account_memory", request);
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |s, cx| {
                if seq != s.map.revision {
                    return;
                }
                s.map.result = match result {
                    Ok(data) if s.map.trail.last().is_some_and(|n| data["id"] == n["id"]) => data,
                    _ => Value::Bool(false),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn node(&self, (i, node): (usize, &Value), cx: &Context<Self>) -> impl IntoElement {
        let doc = label(&["map", node["document"].as_str().unwrap_or(self.document)]);
        let kind = match node["relation"].as_str() {
            Some(rel) => label(&["map", rel]),
            None => label(&["entries", if node["active"] == true { "active" } else { "inactive" }]),
        };
        let terms =
            node["terms"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(" · ");
        let cloud = if node["cloud"] == true || node["cloudOnly"] == true { " · 云端" } else { "" };
        let item = node.clone();
        let text = node["content"].as_str().unwrap_or("").to_owned();
        let muted = Colors::get(cx).muted;
        gpui_kit::base::Button::new(("memory-node", i))
            .flex()
            .flex_col()
            .items_start()
            .min_w_0()
            .w_full()
            .p_2()
            .rounded_md()
            .hover(move |v| v.bg(muted))
            .accessibility_label(format!("{kind} · {doc}"))
            .child(div().text_xs().text_color(Colors::get(cx).primary).child(format!("{kind} · {doc}{cloud} {terms}")))
            .child(div().w_full().truncate().text_sm().child(text))
            .on_click(cx.listener(move |s, _, _, cx| s.select_node(item.clone(), cx)))
    }
    pub(super) fn graph_view(&self, rows: &[&Value], cx: &Context<Self>) -> Div {
        let Some(node) = self.map.trail.last() else {
            return v_flex()
                .gap_1()
                .child(form::status(&label(&["map", "hint"]), false, cx))
                .children(rows.iter().enumerate().map(|(i, n)| self.node((i, n), cx)));
        };
        let data = &self.map.result;
        let record = node.clone();
        let api = self.api.clone();
        let owner = self.owner.clone();
        let mut view = v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(Button::new("graph-back").ghost().label(label(&["map", "back"])).on_click(cx.listener(
                        |s, _, _, cx| {
                            s.map.trail.pop();
                            s.map.revision += 1;
                            if let Some(parent) = s.map.trail.pop() {
                                s.select_node(parent, cx)
                            }
                            cx.notify();
                        },
                    )))
                    .child(Button::new("graph-evidence").ghost().label(label(&["map", "more"])).on_click(
                        move |_, w, cx| history::History::open((api.clone(), owner.clone(), record.clone()), w, cx),
                    )),
            )
            .child(data["focus"]["content"].as_str().or_else(|| node["content"].as_str()).unwrap_or("").to_owned());
        if data.is_null() {
            return view.child("正在加载关联…");
        }
        if data == false {
            return view.child(self.local_connections(node, cx));
        }
        let nodes = data["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
        if nodes.is_empty() {
            return view.child("暂无关联记忆");
        }
        view = view.child(
            label(&["map", "connectionCount"])
                .replace("{shown}", &nodes.len().to_string())
                .replace("{count}", &data["total"].to_string()),
        );
        view.child(
            v_flex()
                .border_l_1()
                .border_color(Colors::get(cx).primary.opacity(0.3))
                .pl_3()
                .children(nodes.iter().enumerate().map(|pair| self.node(pair, cx))),
        )
    }

    pub(super) fn cloud_controls(&self, (i, entry): (usize, &Value), cx: &Context<Self>) -> Option<Div> {
        let key = entry["cloudKey"].as_str()?;
        let parent = self.owner.upgrade()?;
        let cloud = &parent.read(cx).account;
        if cloud.status.is_null() {
            return None;
        }
        let restore = entry["cloudWithdrawn"] == true;
        let caption = if restore {
            "仅本机"
        } else if entry["cloudOnly"] == true {
            "来自其他设备"
        } else {
            "已同步"
        };
        let action = if restore { "恢复同步" } else { "从云端撤回" };
        let request =
            json!({"operation":if restore{"restore"}else{"withdraw"},"key":key,"version":cloud.status["version"]});
        let locked = self.disabled(cx)
            || cloud.failed
            || cloud.busy
            || cloud.status["state"] != "ready"
            || !self.editors.is_empty();
        Some(h_flex().gap_2().text_xs().child(caption).child(
            Button::new(("memory-cloud", i)).ghost().h_7().label(action).disabled(locked).on_click(cx.listener(
                move |s, _, w, cx| {
                    let prompt = w.prompt(
                        PromptLevel::Warning,
                        action,
                        Some(if restore {
                            "恢复上传这条记忆，让同账号的其他设备也能使用？"
                        } else {
                            "其他设备将停止接收，原设备的本地记录仍保留。"
                        }),
                        &["取消", action],
                        cx,
                    );
                    let request = request.clone();
                    let owner = s.owner.clone();
                    cx.spawn(async move |_, cx| {
                        if prompt.await.ok() == Some(1) {
                            let _ = owner.update(cx, |s, cx| s.cloud_action(request, cx));
                        }
                    })
                    .detach();
                },
            )),
        ))
    }
}
