use super::*;
use crate::{appearance::Colors, dialog_controls::Metrics};
use gpui_kit::{
    assets::IconName,
    component::{h_flex, v_flex, Icon},
    prelude::FluentBuilder,
};
use iyw_claw_lib::update::release_history::ReleaseHistoryItem;

#[path = "update_release_row.rs"]
mod row;
use row::Note;

#[derive(Default)]
pub(super) struct History {
    channel: Option<&'static str>,
    list: Option<Result<Vec<Note>, ()>>,
    fallback: Option<Note>,
    request: Option<Task<()>>,
}

fn loading(m: &Metrics, c: Colors) -> Div {
    h_flex()
        .min_h(m.dp(80.))
        .justify_center()
        .gap_2()
        .text_color(c.muted_fg)
        .child(crate::running_badge::spinner(
            m.dp(16.),
            c.muted_fg,
            Duration::from_secs(1),
        ))
        .child(message("releaseHistoryLoading"))
}

impl UpdateCheck {
    pub(super) fn load_notes(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let channel = self
            .preferences
            .as_ref()
            .map_or("stable", |prefs| prefs.channel.as_str());
        if self.history.channel == Some(channel) {
            return;
        }
        self.history.channel = Some(channel);
        self.history.list = None;
        self.history.fallback = None;
        if let Some(items) = self.recent_notes(channel) {
            self.history.list = Some(Ok(items
                .into_iter()
                .map(|item| Note::new(item, cx))
                .collect()));
            cx.notify();
            return;
        }
        self.history.request = Some(cx.spawn(async move |panel, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { release::history(api, channel) })
                .await;
            let _ = panel.update(cx, |s, cx| {
                if let Ok(items) = &result {
                    s.remember_notes(channel, items, cx);
                }
                let rows =
                    result.map(|items| items.into_iter().map(|item| Note::new(item, cx)).collect());
                if rows.is_err() {
                    eprintln!("软件更新的版本说明加载失败");
                }
                s.history.list = Some(rows.map_err(|_| ()));
                s.refresh_fallback(cx);
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn refresh_fallback(&mut self, cx: &mut Context<Self>) {
        self.history.fallback = None;
        if self
            .history
            .list
            .as_ref()
            .is_none_or(|r| r.as_ref().is_ok_and(|v| !v.is_empty()))
        {
            return;
        }
        let Some(release) = self.release.as_ref().filter(|r| !r.notes.is_empty()) else {
            return;
        };
        let item = ReleaseHistoryItem {
            version: release.version.clone(),
            title: String::new(),
            notes: release.notes.clone(),
            published_at: release.pub_date.clone(),
            channel: String::new(),
        };
        self.history.fallback = Some(Note::new(item, cx));
    }

    pub(super) fn release_notes(&self, m: &Metrics, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut heading = h_flex().justify_between().gap_3().flex_shrink_0().child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child(message("releaseHistory")),
        );
        let mut section = v_flex()
            .gap_2()
            .min_h_0()
            .pt(m.dp(12.))
            .border_t_1()
            .border_color(c.border);
        let Some(result) = self.history.list.as_ref() else {
            return section.child(heading).child(loading(m, c));
        };
        if let Ok(rows) = result {
            let count = message("releaseCount").replace("{count}", &rows.len().to_string());
            heading = heading.child(div().text_xs().text_color(c.muted_fg).child(count));
        }
        section = section.child(heading);
        let rows = match result {
            Ok(items) if !items.is_empty() => items.as_slice(),
            other => {
                section = section.child(self.history_notice(other.is_err(), m, cx));
                self.history.fallback.as_slice()
            }
        };
        if rows.is_empty() {
            return section;
        }
        let list = v_flex()
            .id("release-history")
            .role(Role::Region)
            .aria_label(message("releaseHistory"))
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .border_y_1()
            .border_color(c.border)
            .children(
                rows.iter()
                    .enumerate()
                    .map(|(i, n)| n.row((i, self.release.as_deref()), (m, cx))),
            );
        section.child(list)
    }

    fn history_notice(&self, failed: bool, m: &Metrics, cx: &Context<Self>) -> Div {
        let label = if failed {
            "releaseHistoryLoadFailed"
        } else {
            "releaseHistoryEmpty"
        };
        h_flex()
            .justify_between()
            .gap_3()
            .text_color(Colors::get(cx).muted_fg)
            .child(message(label))
            .when(failed, |v| {
                v.child(
                    m.button(
                        "retry-release-history",
                        message("releaseHistoryRetry"),
                        false,
                    )
                    .h(m.dp(32.))
                    .flex_row_reverse()
                    .child(Icon::from(IconName::RefreshCw).size(m.dp(14.)))
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.focus_dialog(w, cx);
                        s.history.channel = None;
                        s.cached_notes = None;
                        s.load_notes(cx)
                    })),
                )
            })
    }
}
