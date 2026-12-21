use super::*;

pub(super) fn disclosure(
    (id, icon, name): (&'static str, Icon, String),
    expanded: bool,
    cx: &App,
) -> Button {
    let c = Colors::get(cx);
    let arrow = if expanded { IconName::ChevronDown } else { IconName::ChevronRight };
    Button::new(id)
        .ghost()
        .aria_expanded(expanded)
        .accessibility_label(name.clone())
        .w_full().h_10().px_3().gap_2().rounded_lg()
        .child(icon.size_4().flex_shrink_0().text_color(c.muted_fg))
        .child(div().flex_1().min_w_0().truncate().text_sm().font_weight(FontWeight::MEDIUM).child(name))
        .child(Icon::from(arrow).size_4().flex_shrink_0().text_color(c.muted_fg))
}

impl Memory {
    pub(super) fn cloud_busy(&self, cx: &App) -> bool {
        self.account.busy || self.dirty(cx) || self.saving || self.editing_entry(cx)
    }

    pub(super) fn cloud_summary(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let status = &self.account.status;
        let locked = status["locked"] == true;
        let state = status["state"].as_str().unwrap_or("connecting");
        let visible = !locked && !self.account.failed;
        let compact = self.content_width < 480.;
        let text = v_flex().min_w_0().gap_1()
            .when(!compact, |v| v.flex_1())
            .when(compact, |v| v.w_full())
            .text_xs().line_height(rems(1.25)).text_color(c.muted_fg)
            .child(self.cloud_heading(visible, state, c))
            .child(label(&["cloud", if locked { "locked" } else { "hint" }]))
            .when(visible, |v| v.children(cloud_counts(status, c)))
            .children(self.cloud_alert(locked, c));
        h_flex().w_full().gap_3().border_b_1().border_color(c.border).pb_3()
            .when(compact, |v| v.flex_col().items_start())
            .child(text)
            .when(!locked && state != "signed_out" && !status.is_null(), |v| {
                v.child(self.sync_button(state, cx))
            })
    }

    fn cloud_heading(&self, visible: bool, state: &str, c: Colors) -> Div {
        let status = &self.account.status;
        let key = match state {
            "signed_out" if status["locked"] == true => "protected",
            _ if self.account.failed => "offline",
            "ready" if !visible => "connecting",
            "ready" | "signed_out" | "disabled" | "offline" => state,
            _ => "connecting",
        };
        let icon = match key {
            "offline" | "signed_out" | "protected" | "disabled" => IconName::CloudOff,
            _ => IconName::Cloud,
        };
        let count = status["count"].as_u64().unwrap_or_default();
        let summary = label(&["cloud", key]).replace("{count}", &count.to_string());
        let last = status["lastSync"].as_str().filter(|_| visible)
            .and_then(|time| crate::relative_time::local_date_text(time, "%Y-%m-%d %H:%M"));
        let title = label(&["cloud", "title"]);
        h_flex().flex_wrap().gap_2()
            .child(h_flex().gap_2()
                .child(Icon::from(icon).size_4().text_color(c.primary_text()))
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(c.foreground).child(title)))
            .child(div().id("cloud-state").role(Role::Status).text_color(c.primary_text()).child(summary))
            .children(last.map(|date| h_flex().gap_1()
                .child(Icon::from(IconName::Clock).size_3())
                .child(date)))
    }

    fn cloud_alert(&self, locked: bool, c: Colors) -> Option<impl IntoElement> {
        let detail = self.account.status["detail"].as_str().map(str::trim).filter(|s| !s.is_empty());
        let message = if self.account.failed {
            "暂时无法获取同步状态，请稍后重新加载。"
        } else if locked {
            return None;
        } else {
            detail?
        };
        Some(div().id("cloud-alert").role(Role::Alert).text_color(c.danger()).child(message.to_owned()))
    }

    fn sync_button(&self, state: &str, cx: &Context<Self>) -> Button {
        Button::new("sync-account-memory")
            .outline().h_8().px_3().rounded_full().flex_shrink_0()
            .icon(Icon::from(IconName::RefreshCw).size_3p5())
            .label(label(&["cloud", "sync"]))
            .disabled(state == "disabled" || self.cloud_busy(cx))
            .loading(self.account.busy)
            .on_click(cx.listener(|s, _, _, cx| s.cloud_action(json!({"operation":"sync"}), cx)))
    }
}

fn cloud_counts(status: &Value, c: Colors) -> impl Iterator<Item = Div> + '_ {
    ["excluded", "pending"].into_iter().filter_map(move |key| {
        let count = status[key].as_u64().filter(|n| *n > 0)?;
        let text = label(&["cloud", key]).replace("{count}", &count.to_string());
        Some(div().when(key == "pending", |v| v.text_color(c.foreground)).child(text))
    })
}
