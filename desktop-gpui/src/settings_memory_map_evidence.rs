use super::*;
use std::collections::HashSet;

const NODE_LIMIT: usize = 3;

#[derive(Default)]
pub(super) struct Evidence {
    chats: Vec<Value>,
    targets: HashSet<String>,
    delivered: usize,
    used: usize,
    reviewed: usize,
}

impl Evidence {
    fn collect(history: Vec<Value>, receipts: Vec<Value>) -> Self {
        let latest = history.first().unwrap_or(&Value::Null);
        let mut ids = HashSet::new();
        let chats = latest["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| s["availability"] == "available")
            .map(|s| &s["conversation"])
            .filter(|s| s["id"].as_i64().is_some_and(|id| ids.insert(id)))
            .take(NODE_LIMIT)
            .cloned()
            .collect();
        let targets = latest["item"]["relations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r["target_id"].as_str().map(str::to_owned))
            .collect();
        Self {
            chats,
            targets,
            delivered: receipts.len(),
            reviewed: receipts
                .iter()
                .filter(|r| r["feedback"].as_str().is_some_and(|v| !v.is_empty()))
                .count(),
            used: receipts.iter().filter(|r| r["feedback"] == "used").count(),
        }
    }

    fn review(&self) -> String {
        if self.reviewed == 0 {
            return label(&["map", "unknown"]);
        }
        label(&["map", "reviews"])
            .replace("{used}", &self.used.to_string())
            .replace("{reviewed}", &self.reviewed.to_string())
    }
}

impl Entries {
    pub(super) fn refresh_evidence(&mut self, cx: &mut Context<Self>) {
        let Some(current) = self.focus_entry().filter(|n| n["cloudOnly"] != true) else {
            return;
        };
        let Some(id) = current["id"].as_str().map(str::to_owned) else {
            return;
        };
        let api = self.api.clone();
        let seq = self.map.revision;
        self.map.evidence = None;
        self.map.evidence_task = Some(cx.spawn(async move |view, cx| {
            let history = api.read_async::<Vec<Value>>(
                cx.background_executor(),
                "get_user_memory_history",
                json!({"id":id}),
            );
            let receipts = api.read_async::<Vec<Value>>(
                cx.background_executor(),
                "get_user_memory_receipts",
                json!({"id":id}),
            );
            let result = match history.await {
                Ok(h) => receipts.await.map(|r| Evidence::collect(h, r)),
                Err(e) => Err(e),
            };
            let _ = view.update(cx, |s, cx| {
                if s.map.revision == seq {
                    s.map.evidence_task.take();
                    s.map.evidence = Some(result);
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn evidence_card(&self, current: &Value, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let data = match &self.map.evidence {
            Some(Ok(data)) => data,
            Some(Err(e)) => return self.graph_error(e, true, cx),
            None => return form::status(&label(&["entries", "loading"]), false, cx).text_xs(),
        };
        let sources = source_ids(current);
        let local = self.map.result["nodes"].as_array().is_none_or(Vec::is_empty);
        let deliveries = label(&["map", "deliveries"]).replace("{count}", &data.delivered.to_string());
        let history = crate::sidebar_controls::icon(include_bytes!("../assets/sidebar/History.svg"), 16.);
        let usage = box_view(c)
            .child(h_flex().gap_2().child(history).child(deliveries))
            .child(
                h_flex()
                    .gap_2()
                    .child(Icon::from(IconName::ThumbsUp).size_4().text_color(c.muted_fg))
                    .child(data.review()),
            );
        v_flex()
            .w_full()
            .min_w_0()
            .gap_3()
            .pl_3()
            .border_l_1()
            .border_color(c.primary.opacity(0.3))
            .text_xs()
            .line_height(rems(1.))
            .child(self.source_card(data, sources.len(), cx))
            .when(local, |v| {
                v.children(self.local_relations(current, (&data.targets, &sources), cx))
            })
            .child(usage)
    }

    fn source_card(&self, evidence: &Evidence, count: usize, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let head = h_flex()
            .gap_2()
            .text_color(c.muted_fg)
            .child(Icon::from(IconName::BookOpen).size_4())
            .child(label(&["map", "sources"]).replace("{count}", &count.to_string()));
        box_view(c)
            .child(head)
            .when(evidence.chats.is_empty(), |v| v.child(label(&["map", "noChat"])))
            .children(evidence.chats.iter().enumerate().map(|(i, chat)| {
                let title = chat["title"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| label(&["authority", "sourceConversation"]));
                let conversation = chat.clone();
                let owner = self.owner.clone();
                link(("map-source", i), title, c).on_click(move |_, w, cx| {
                    let _ = owner.update(cx, |s, cx| s.open_source(conversation.clone(), w, cx));
                })
            }))
    }

    fn local_relations(
        &self,
        current: &Value,
        (targets, sources): (&HashSet<String>, &HashSet<&str>),
        cx: &Context<Self>,
    ) -> Option<Div> {
        let c = Colors::get(cx);
        let rows = self.data["entries"].as_array()?;
        let links: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(_, e)| self.map.matches(e) && e["id"] != current["id"])
            .filter_map(|(i, row)| {
                let direct = targets.contains(row["id"].as_str()?);
                if !direct && source_ids(row).is_disjoint(sources) {
                    return None;
                }
                let kind = label(&["map", if direct { "relation" } else { "shared" }]);
                let text = format!("{kind}  {}", row["content"].as_str()?);
                Some(
                    link(("map-local", i), text, c).on_click(cx.listener(move |s, _, _, cx| {
                        if let Some(row) = s.data["entries"].get(i).cloned() {
                            s.select_entry(row, cx);
                        }
                    })),
                )
            })
            .take(NODE_LIMIT)
            .collect();
        (!links.is_empty()).then(|| box_view(c).children(links))
    }
}

fn source_ids(entry: &Value) -> HashSet<&str> {
    entry["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .collect()
}

fn box_view(c: Colors) -> Div {
    v_flex()
        .min_w_0()
        .w_full()
        .gap_2()
        .p_3()
        .rounded_md()
        .border_1()
        .border_color(c.border)
        .bg(c.background)
}

fn link(id: (&'static str, usize), title: String, c: Colors) -> gpui_kit::base::Button {
    gpui_kit::base::Button::new(id)
        .accessibility_label(title.clone())
        .w_full()
        .min_w_0()
        .flex()
        .gap_1p5()
        .items_center()
        .rounded_sm()
        .text_xs()
        .when(id.0 == "map-source", |v| {
            v.child(Icon::from(IconName::MessageSquare).size_3())
        })
        .hover(move |s| s.underline().text_color(c.primary_text()))
        .focus_visible(move |s| s.bg(c.muted))
        .child(div().flex_1().min_w_0().truncate().child(title))
        .child(Icon::from(IconName::ArrowUpRight).size_3())
}
