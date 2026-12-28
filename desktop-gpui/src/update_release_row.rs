use super::*;
use crate::{appearance::Colors, dialog_controls::Metrics};
use gpui_kit::{
    assets::IconName,
    component::{
        h_flex,
        text::{TextView, TextViewState, TextViewStyle},
        v_flex, ActiveTheme, Icon,
    },
    prelude::FluentBuilder,
};
use iyw_claw_lib::update::release_history::ReleaseHistoryItem;

pub(super) struct Note {
    version: String,
    published: Option<String>,
    title: SharedString,
    body: Option<Entity<TextViewState>>,
}

impl Note {
    pub(super) fn new(item: ReleaseHistoryItem, cx: &mut App) -> Self {
        let version = item
            .version
            .trim()
            .trim_start_matches(['v', 'V'])
            .to_owned();
        let body =
            (!item.notes.is_empty()).then(|| cx.new(|cx| TextViewState::markdown(&item.notes, cx)));
        Self {
            version,
            published: item.published_at,
            title: item.title.into(),
            body,
        }
    }

    fn date(&self) -> Option<String> {
        let english = crate::native_language::english();
        let pattern = if english {
            "%b %-d, %Y"
        } else {
            "%Y年%-m月%-d日"
        };
        self.published
            .as_deref()
            .and_then(|s| crate::relative_time::local_date_text(s, pattern))
    }

    fn header(
        &self,
        (index, available): (usize, Option<&Release>),
        (m, cx): (&Metrics, &App),
    ) -> Div {
        let c = Colors::get(cx);
        let current = release::current_version() == self.version;
        let offered = available.filter(|r| r.version == self.version);
        let versions = h_flex()
            .flex_wrap()
            .min_w_0()
            .gap(m.dp(8.))
            .child(
                div()
                    .font_family(cx.theme().mono_font_family.clone())
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!("v{}", self.version)),
            )
            .when(index == 0, |v| v.child(marker("releaseLatest", m, c)))
            .when(current, |v| v.child(marker("releaseCurrent", m, c)))
            .when(offered.is_some(), |v| {
                v.child(marker("releaseAvailable", m, c))
            })
            .when(offered.is_some_and(Release::required), |v| {
                v.child(
                    h_flex()
                        .gap_1()
                        .text_xs()
                        .text_color(c.danger())
                        .child(Icon::from(IconName::ShieldAlert).size(m.dp(12.)))
                        .child(message("requiredUpdate")),
                )
            });
        h_flex()
            .flex_wrap()
            .justify_between()
            .gap_x(m.dp(12.))
            .gap_y(m.dp(8.))
            .child(versions)
            .when_some(self.date(), |v, date| {
                v.child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(c.muted_fg)
                        .child(date),
                )
            })
    }

    fn content(&self) -> AnyElement {
        match &self.body {
            Some(body) => TextView::new(body)
                .style(TextViewStyle::default().paragraph_gap(rems(0.5)))
                .selectable(true)
                .on_link_click(|uri, _, _, cx| {
                    if url::Url::parse(uri.as_str())
                        .is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
                    {
                        cx.open_url(uri.as_str());
                    }
                })
                .into_any_element(),
            None => div().child(message("none")).into_any_element(),
        }
    }

    pub(super) fn row(
        &self,
        (index, available): (usize, Option<&Release>),
        (m, cx): (&Metrics, &App),
    ) -> Div {
        let c = Colors::get(cx);
        let header = self.header((index, available), (m, cx));
        v_flex()
            .gap(m.dp(8.))
            .py(m.dp(12.))
            .px(m.dp(4.))
            .flex_shrink_0()
            .when(index > 0, |v| v.border_t_1().border_color(c.border))
            .child(header)
            .when(!self.title.is_empty(), |v| {
                v.child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.foreground.opacity(0.9))
                        .child(self.title.clone()),
                )
            })
            .child(
                div()
                    .text_size(m.dp(12.))
                    .line_height(m.dp(24.))
                    .when(self.body.is_some(), |v| v.pb(m.dp(8.)))
                    .text_color(c.muted_fg)
                    .child(self.content()),
            )
    }
}

fn marker(key: &str, m: &Metrics, c: Colors) -> Div {
    div()
        .flex_shrink_0()
        .rounded(m.dp(4.))
        .border_1()
        .border_color(c.border)
        .px(m.dp(6.))
        .py(m.dp(2.))
        .text_size(m.dp(11.))
        .line_height(m.dp(16.))
        .text_color(c.muted_fg)
        .child(message(key))
}
