use super::{release, UpdateCheck};
use crate::{appearance::Colors, dialog_controls::Metrics};
use gpui_kit::{
    assets::IconName,
    component::{h_flex, text::TextView, v_flex, ActiveTheme, Icon},
    prelude::FluentBuilder,
    *,
};

const DESCRIPTION: &str =
    "点击检查后会从配置的发布源拉取最新版本信息，有新版本时可直接下载并安装。";

impl UpdateCheck {
    fn header(&self, m: &Metrics, c: Colors) -> Div {
        v_flex()
            .gap(m.dp(6.))
            .pr(m.dp(40.))
            .child(
                h_flex()
                    .gap(m.dp(8.))
                    .text_size(m.dp(18.))
                    .line_height(m.dp(28.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(Icon::from(IconName::CircleArrowUp).size(m.dp(20.)).text_color(c.primary_text()))
                    .child("软件更新"),
            )
            .child(div().text_color(c.muted_fg).child(DESCRIPTION))
    }

    fn status(&self) -> (IconName, String, bool) {
        if self.fetching || self.result.is_none() {
            return (IconName::LoaderCircle, "正在检查更新…".into(), false);
        }
        if let Some(error) = self
            .error
            .as_ref()
            .or_else(|| self.result.as_ref().and_then(|r| r.as_ref().err()))
        {
            return (IconName::TriangleAlert, error.clone(), true);
        }
        if self.downloading {
            let (bytes, total) = self.downloaded;
            let label = if total > 0 && bytes >= total {
                "正在校验更新…"
            } else {
                "正在下载更新…"
            };
            return (IconName::LoaderCircle, label.into(), false);
        }
        if self.installer.is_some() {
            return (
                IconName::CircleCheck,
                crate::native_language::label("SystemSettings", &["updateDownloadedHint"])
                    .unwrap_or("更新包已下载并校验，可立即安装。")
                    .into(),
                false,
            );
        }
        match self.available() {
            Some(version) => (IconName::ArrowUp, format!("发现新版本 v{version}"), false),
            None => (IconName::CircleCheck, "当前已是最新版本".into(), false),
        }
    }

    fn status_line(&self, m: &Metrics, c: Colors) -> Div {
        let (icon, label, error) = self.status();
        h_flex()
            .items_start()
            .gap(m.dp(8.))
            .text_color(if error { c.danger() } else if !self.checking() { c.primary_text() } else { c.muted_fg })
            .child(
                Icon::from(icon)
                    .size(m.dp(16.))
                    .mt(m.dp(2.))
                    .flex_shrink_0(),
            )
            .child(div().flex_1().min_w_0().child(label))
    }

    fn progress(&self, m: &Metrics, c: Colors) -> Div {
        let (bytes, total) = self.downloaded;
        let percent = bytes
            .saturating_mul(100)
            .checked_div(total)
            .unwrap_or(0)
            .min(100);
        v_flex()
            .gap(m.dp(8.))
            .text_size(m.dp(12.))
            .text_color(c.muted_fg)
            .child(
                h_flex()
                    .justify_between()
                    .child("正在下载更新…")
                    .child(format!("{percent}%")),
            )
            .child(
                div()
                    .h(m.dp(6.))
                    .rounded_full()
                    .bg(c.muted)
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(relative(percent as f32 / 100.))
                            .rounded_full()
                            .bg(c.primary),
                    ),
            )
    }

    fn details(&self, m: &Metrics, c: Colors) -> Div {
        let Some(Ok(Some(release))) = &self.result else {
            return div();
        };
        let mut details = v_flex()
            .gap(m.dp(12.))
            .pt(m.dp(16.))
            .border_t_1()
            .border_color(c.border)
            .child(
                h_flex()
                    .gap(m.dp(8.))
                    .text_size(m.dp(12.))
                    .child(format!("最新版本: v{}", release.version))
                    .child(
                        div()
                            .rounded(m.dp(4.))
                            .border_1()
                            .border_color(c.border)
                            .px(m.dp(6.))
                            .py(m.dp(2.))
                            .text_color(c.muted_fg)
                            .child("稳定版"),
                    ),
            );
        if let Some(notes) = &self.notes {
            details = details.child(
                div()
                    .id("update-release-notes")
                    .max_h(m.dp(224.))
                    .overflow_y_scroll()
                    .border_l_2()
                    .border_color(c.border)
                    .pl(m.dp(12.))
                    .text_size(m.dp(12.))
                    .line_height(m.dp(24.))
                    .text_color(c.muted_fg)
                    .child(TextView::new(notes).selectable(true)),
            );
        }
        if let Err(error) = release.installer() {
            details = details.child(
                div()
                    .text_color(c.danger())
                    .text_size(m.dp(12.))
                    .child(error),
            );
        }
        details
    }

    fn action(&self, m: &Metrics, cx: &Context<Self>) -> AnyElement {
        if self.checking() {
            return m
                .button(
                    "update-busy",
                    if self.fetching {
                        "正在检查…"
                    } else {
                        "正在更新…"
                    },
                    true,
                )
                .disabled(true)
                .bg(cx.theme().primary)
                .text_color(cx.theme().primary_foreground)
                .opacity(0.5)
                .into_any_element();
        }
        if self.installer.is_some() {
            let label = crate::native_language::label("SystemSettings", &["installDownloadedUpdate"])
                .unwrap_or("已就绪，立即更新");
            let primary = cx.theme().primary;
            return m
                .button("install-update", label, true)
                .hover(move |s| s.bg(primary.opacity(0.8)))
                .bg(primary)
                .text_color(cx.theme().primary_foreground)
                .flex_row_reverse()
                .child(Icon::from(IconName::CircleArrowUp).size(m.dp(16.)))
                .on_click(cx.listener(|s, _, _, cx| {
                    if let Some(installer) = &s.installer {
                        cx.open_with_system(&installer.path);
                    }
                }))
                .into_any_element();
        }
        self.available_action(m, cx)
    }

    fn available_action(&self, m: &Metrics, cx: &Context<Self>) -> AnyElement {
        let hover=cx.theme().primary.opacity(0.90);
        if let Some(Ok(Some(release))) = &self.result {
            let label = if self.error.is_some() {
                "重试更新".into()
            } else {
                format!("升级到 v{}", release.version)
            };
            return m
                .button("download-update", label, true)
                .hover(move|s|s.bg(hover))
                .bg(cx.theme().primary)
                .text_color(cx.theme().primary_foreground)
                .flex_row_reverse()
                .disabled(release.installer().is_err())
                .child(Icon::from(IconName::Download).size(m.dp(16.)))
                .when(release.installer().is_err(), |b| b.opacity(0.5))
                .on_click(cx.listener(|s, _, _, cx| {
                    if s.result
                        .as_ref()
                        .and_then(|r| r.as_ref().ok())
                        .and_then(|r| r.as_ref())
                        .is_some_and(|r| r.installer().is_ok())
                    {
                        s.download(cx);
                    }
                }))
                .into_any_element();
        }
        m.button("check-update", "检查更新", true)
            .hover(move|s|s.bg(hover))
            .bg(cx.theme().primary)
            .text_color(cx.theme().primary_foreground)
            .flex_row_reverse()
            .child(Icon::from(IconName::RefreshCw).size(m.dp(16.)))
            .on_click(cx.listener(|s, _, _, cx| s.query(cx)))
            .into_any_element()
    }
}

impl Render for UpdateCheck {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = Metrics::new(self.scale.get(), cx);
        let c = Colors::get(cx);
        let mut section = v_flex()
            .gap(m.dp(16.))
            .py(m.dp(16.))
            .border_y_1()
            .border_color(c.border)
            .child(
                h_flex()
                    .justify_between()
                    .gap(m.dp(16.))
                    .child(div().text_color(c.muted_fg).child("当前版本"))
                    .child(format!("v{}", release::current_version())),
            )
            .child(self.status_line(&m, c));
        if self.downloading {
            section = section.child(self.progress(&m, c));
        }
        if self.available().is_some() {
            section = section.child(self.details(&m, c));
        }
        v_flex()
            .id("software-update-body")
            .relative()
            .w_full()
            .max_h(w.viewport_size().height - px(32.))
            .overflow_y_scroll()
            .p(m.dp(24.))
            .gap(m.dp(24.))
            .font(crate::dialog_controls::font())
            .text_size(m.dp(14.))
            .line_height(m.dp(20.))
            .text_color(c.foreground)
            .child(self.header(&m, c))
            .child(section)
            .child(h_flex().justify_end().child(self.action(&m, cx)))
            .child(m.close())
    }
}
