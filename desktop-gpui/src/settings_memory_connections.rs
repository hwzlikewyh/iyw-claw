use super::map_view::bounded_scroll;
use super::*;
use gpui_kit::base::Button as NodeButton;

impl Entries {
    pub(super) fn connections(&self, cx: &Context<Self>) -> Div {
        let mut column = v_flex().min_w_0().gap_3();
        let result = &self.map.result;
        let nodes = result["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
        if let Some(error) = &self.map.error {
            column = column.child(self.graph_error(error, false, cx));
        } else if result.is_null() || nodes.is_empty() {
            let note = if result.is_null() {
                label(&["entries", "loading"])
            } else {
                label(&["map", "unavailable"])
            };
            column = column.child(form::status(&note, false, cx).text_xs());
        } else {
            let count = result["total"].as_u64().unwrap_or(nodes.len() as u64);
            let heading = label(&["map", "connectionCount"])
                .replace("{shown}", &nodes.len().to_string())
                .replace("{count}", &count.to_string());
            let content = v_flex()
                .w_full()
                .min_w_0()
                .gap_2()
                .child(div().text_xs().font_weight(FontWeight::MEDIUM).child(heading))
                .child(self.connections_list(nodes, cx));
            column = column.child(content);
        }
        if let Some(focus) = self.focus_entry().filter(|e| e["cloudOnly"] != true) {
            column = column.child(self.evidence_card(focus, cx));
        }
        column
    }

    fn connections_list(&self, nodes: &[Value], cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let branch = c.primary.opacity(0.3);
        let handle = &self.map.related_scroll;
        let list = v_flex()
            .id("memory-neighbors")
            .w_full()
            .min_w_0()
            .max_h(rems(16.))
            .overflow_hidden()
            .track_scroll(handle)
            .border_l_1()
            .border_color(branch)
            .pr_1()
            .children(nodes.iter().enumerate().map(|(i, node)| {
                h_flex()
                    .w_full()
                    .min_w_0()
                    .flex_shrink_0()
                    .child(div().h(px(1.)).w_3().flex_shrink_0().bg(branch))
                    .child(self.related_node((i, node), cx))
            }));
        bounded_scroll("memory-neighbor-scroll", list, handle)
    }

    fn related_node(&self, (i, node): (usize, &Value), cx: &Context<Self>) -> NodeButton {
        let c = Colors::get(cx);
        let doc = label(&["map", node["document"].as_str().unwrap_or(self.document)]);
        let relation = node["relation"].as_str().unwrap_or("relation");
        let title = format!("{} · {doc}", label(&["map", relation]));
        let text = node["content"].as_str().unwrap_or("").to_owned();
        NodeButton::new(("memory-node", i))
            .accessibility_label(format!("{title} {text}"))
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .items_start()
            .p_2()
            .gap_1()
            .text_xs()
            .line_height(rems(1.))
            .rounded_md()
            .hover(move |s| s.bg(c.muted))
            .focus_visible(move |s| s.bg(c.muted))
            .child(relation_heading(&title, node["cloud"] == true, c))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_sm()
                    .line_height(rems(1.25))
                    .line_clamp(2)
                    .overflow_hidden()
                    .child(text),
            )
            .children(topic_hint(node, c))
            .on_click(cx.listener(move |s, _, _, cx| {
                if let Some(node) = s.map.result["nodes"].get(i).cloned() {
                    s.follow_node(node, cx);
                }
            }))
    }

    pub(super) fn graph_error(&self, message: &str, evidence: bool, cx: &Context<Self>) -> Div {
        v_flex()
            .min_w_0()
            .items_start()
            .gap_1()
            .child(form::status(message, true, cx).text_xs())
            .child(
                Button::new(if evidence { "evidence-retry" } else { "graph-retry" })
                    .ghost()
                    .h_8()
                    .rounded_full()
                    .label(label(&["map", "retry"]))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if evidence {
                            s.refresh_evidence(cx)
                        } else {
                            s.retry_node(cx)
                        }
                    })),
            )
    }
}

fn relation_heading(title: &str, cloud: bool, c: Colors) -> Div {
    h_flex()
        .w_full()
        .min_w_0()
        .gap_1()
        .text_color(c.primary_text())
        .font_weight(FontWeight::MEDIUM)
        .child(div().min_w_0().child(title.to_owned()))
        .when(cloud, |v| {
            v.child(Icon::from(IconName::Cloud).size_3().flex_shrink_0())
        })
        .child(
            Icon::from(IconName::ArrowUpRight)
                .size_3()
                .ml_auto()
                .flex_shrink_0(),
        )
}

fn topic_hint(node: &Value, c: Colors) -> Option<Div> {
    if node["relation"] != "topic" {
        return None;
    }
    let terms = node["terms"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(" · ");
    (!terms.is_empty()).then(|| {
        div()
            .w_full()
            .text_color(c.muted_fg)
            .child(label(&["map", "topics"]).replace("{keywords}", &terms))
    })
}
