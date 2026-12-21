use super::*;
use crate::appearance::{Appearance, Colors};

impl Workspace {
    pub(super) fn account_theme_row(&self, cx: &Context<Self>) -> Div {
        let colors = Colors::get(cx);
        let selected = Appearance::selected(cx);
        let mut group = h_flex()
            .gap(px(2.))
            .p(px(2.))
            .bg(colors.muted)
            .rounded(px(8.));
        for (mode, label, glyph) in [
            (
                Appearance::Light,
                "浅色",
                include_bytes!("../assets/account/Sun.svg").as_slice(),
            ),
            (
                Appearance::Dark,
                "深色",
                include_bytes!("../assets/account/Moon.svg").as_slice(),
            ),
            (
                Appearance::System,
                "跟随系统",
                include_bytes!("../assets/account/Monitor.svg").as_slice(),
            ),
        ] {
            group = group.child(
                Button::new(label)
                    .accessibility_label(label)
                    .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(label).build(w, cx))
                    .selected(selected == mode)
                    .aria_toggled((selected == mode).into())
                    .hover(move |v| v.bg(colors.background.opacity(0.75)))
                    .focus_visible(move |v| v.bg(colors.background).text_color(colors.primary_text()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(28.))
                    .h(px(24.))
                    .rounded(px(6.))
                    .text_color(colors.foreground)
                    .when(selected == mode, |s| s.bg(colors.background).shadow_sm())
                    .child(controls::icon(glyph, 14.))
                    .on_click(cx.listener(move |s, _, w, cx| s.apply_appearance(mode, w, cx))),
            );
        }
        h_flex()
            .mx(px(16.))
            .mb(px(12.))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(14.))
            .justify_between()
            .bg(colors.muted.opacity(0.35))
            .text_size(px(11.))
            .child(text("外观"))
            .child(group)
    }

    pub(super) fn account_identity(&self, cx: &Context<Self>) -> Div {
        let p = &self.home.account.profile;
        let c = Colors::get(cx);
        let mut user = h_flex()
            .gap(px(4.))
            .text_xs()
            .text_color(c.muted_fg)
            .child(text(p.user_id.clone().unwrap_or_else(|| "已登录".into())));
        if let Some(id) = p.user_id.clone() {
            user = user.child(
                Button::new("copy-account-id")
                    .accessibility_label("复制用户 ID")
                    .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new("复制用户 ID").build(w, cx))
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .hover(move |v| v.bg(c.muted).text_color(c.foreground))
                    .focus_visible(move |v| v.bg(c.muted).text_color(c.primary_text()))
                    .child(controls::icon(
                        include_bytes!("../assets/account/Copy.svg"),
                        12.,
                    ))
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(id.clone()))
                    }),
            );
        }
        v_flex()
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text(p.display().to_owned())),
            )
            .child(user)
    }
}
