use super::map_view::{bounded_scroll, note};
use super::*;
use gpui_kit::base::SelectableText;

const CONTENT_HEIGHT: f32 = 10.;

impl Entries {
    pub(super) fn focus_card(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut card = v_flex()
            .min_w_0()
            .w_full()
            .items_start()
            .gap_3()
            .rounded_lg()
            .p_4()
            .border_1()
            .border_color(c.primary.opacity(0.4))
            .bg(c.background);
        let Some(entry) = self.focus_entry() else {
            let status = if self.map.error.is_some() {
                label(&["map", "unavailable"])
            } else {
                label(&["entries", "loading"])
            };
            return card.child(note(&status, c));
        };
        card = card
            .child(self.focus_metadata(entry, c))
            .child(self.focus_text(entry))
            .children(self.cloud_controls((0, entry), cx));
        if entry["cloudOnly"] != true {
            card = card.child(self.history_button(cx));
        }
        card
    }

    fn focus_metadata(&self, entry: &Value, c: Colors) -> Div {
        let doc = self
            .map
            .selected
            .as_ref()
            .and_then(|v| v["document"].as_str())
            .unwrap_or(self.document);
        let scope = if entry["scopeType"] == "global" {
            "global"
        } else {
            "workspace"
        };
        let active = if entry["active"] == true {
            "active"
        } else {
            "inactive"
        };
        let title = format!(
            "{} · {} · {}",
            label(&["map", doc]),
            label(&["overview", scope]),
            label(&["entries", active])
        );
        h_flex()
            .gap_2()
            .min_w_0()
            .w_full()
            .text_xs()
            .line_height(rems(1.))
            .text_color(c.muted_fg)
            .child(
                Icon::from(IconName::Network)
                    .size_4()
                    .flex_shrink_0()
                    .text_color(c.primary),
            )
            .child(div().min_w_0().flex_1().child(title))
    }

    fn history_button(&self, cx: &Context<Self>) -> Button {
        let more = label(&["map", "more"]);
        Button::new("graph-evidence")
            .ghost()
            .rounded_full()
            .h_8()
            .px_3()
            .max_w_full()
            .icon(crate::sidebar_controls::icon(
                include_bytes!("../assets/sidebar/History.svg"),
                16.,
            ))
            .accessibility_label(more.clone())
            .label(more)
            .tooltip(label(&["authority", "history"]))
            .on_click(cx.listener(|s, _, w, cx| {
                if let Some(record) = s.focus_entry().filter(|n| n["cloudOnly"] != true) {
                    history::History::open((s.api.clone(), s.owner.clone(), record.clone()), w, cx);
                }
            }))
    }

    fn focus_text(&self, entry: &Value) -> Div {
        let handle = &self.map.content_scroll;
        let content = entry["content"].as_str().unwrap_or_default().to_owned();
        let body = div()
            .id("memory-current-body")
            .role(Role::Region)
            .aria_label(content.clone())
            .w_full()
            .min_w_0()
            .pr_1()
            .max_h(rems(CONTENT_HEIGHT))
            .track_scroll(handle)
            .overflow_hidden()
            .text_sm()
            .line_height(rems(1.5))
            .font_weight(FontWeight::MEDIUM)
            .child(SelectableText::new("memory-current-text", content).in_paint_order());
        bounded_scroll("memory-content-scroll", body, handle)
    }
}
