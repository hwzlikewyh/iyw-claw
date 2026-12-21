use super::*;

impl Entries {
    pub(super) fn local_connections(&self, node: &Value, cx: &Context<Self>) -> Div {
        let sources = node["sources"].as_array().map(Vec::as_slice).unwrap_or_default();
        let same_document = node["document"].as_str().unwrap_or(self.document) == self.document;
        let mut view = v_flex().gap_2().child(
            h_flex()
                .flex_wrap()
                .gap_2()
                .child(form::status("关联服务暂不可用，仅显示本页有共同来源的记忆。", false, cx))
                .child(
                    Button::new("graph-retry")
                        .outline()
                        .h_8()
                        .rounded_full()
                        .label(label(&["map", "retry"]))
                        .on_click(cx.listener(|s, _, _, cx| s.retry_node(cx))),
                ),
        );
        let mut found = false;
        for (i, entry) in self.data["entries"].as_array().into_iter().flatten().enumerate() {
            if same_document && entry["id"] == node["id"] {
                continue;
            }
            if !self.map.matches(entry) {
                continue;
            }
            let shared = entry["sources"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|v| v.as_str().is_some_and(|s| !s.trim().is_empty()) && sources.contains(v));
            if shared {
                let mut related = entry.clone();
                related["relation"] = json!("source");
                view = view.child(self.node((i, &related), cx));
                found = true;
            }
        }
        view.when(!found, |v| v.child(form::status("本页没有其他同源记忆", false, cx)))
    }
}
