use super::*;
use crate::dialog_controls::Metrics;
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;

impl Workspace {
    fn account_menu_action(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_account_menu(w, cx);
        match key {
            "manager" => self.session_manager(w, cx),
            "account" => self.open_account(w, cx),
            "logout" => self.open_logout(w, cx),
            "connectors" => self.open_page("连接器", "/native-market?section=connectors", w, cx),
            "system" => self.check_update_dialog(w, cx),
            "appearance" | "usage" | "user-memory" => self.open_settings_section(key, w, cx),
            _ => {}
        }
        cx.notify();
    }

    fn menu_action(&self, key: &'static str, label: &'static str, cx: &Context<Self>) -> Button {
        let colors = crate::appearance::Colors::get(cx);
        Button::new(key)
            .accessibility_label(label)
            .flex()
            .items_center()
            .justify_start()
            .h(px(32.))
            .px(px(12.))
            .rounded(px(10.))
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(12.))
            .hover(move |s| s.bg(colors.muted))
            .focus_visible(move |v| v.bg(colors.muted).text_color(colors.primary_text()))
            .active(move |v| v.bg(colors.primary.opacity(0.1)))
            .gap(px(4.))
            .when(matches!(key, "manager" | "system" | "logout"), |button| {
                let icon = match key {
                    "manager" => IconName::ListTodo,
                    "system" => IconName::RefreshCw,
                    _ => IconName::LogOut,
                };
                button.child(Icon::from(icon).size(px(12.)).flex_shrink_0())
            })
            .child(text(label))
            .on_click(cx.listener(move |s, _, w, cx| s.account_menu_action(key, w, cx)))
    }
    fn menu_guest(&self, cx: &Context<Self>) -> Div {
        let colors = crate::appearance::Colors::get(cx);
        let failed = self.home.account.error.is_some();
        let label = if failed { "重试" } else { "登录" };
        let login = Metrics::new(1., cx)
            .button("account-access", label, true)
            .h(px(32.))
            .bg(colors.primary)
            .disabled(!self.home.account.checked || self.home.account.refreshing.is_some())
            .on_click(cx.listener(move |s, _, w, cx| {
                if failed {
                    s.refresh_account(w, cx);
                } else {
                    s.account_menu_action("account", w, cx);
                }
            }));
        v_flex()
            .p(px(16.))
            .gap(px(12.))
            .child(div().text_sm().child(text(
                if !self.home.account.checked || self.home.account.refreshing.is_some() {
                    "加载中..."
                } else {
                    "未登录"
                },
            )))
            .when_some(self.home.account.error.clone(), |b, e| {
                b.child(div().text_xs().text_color(rgb(0xe7000b)).child(text(e)))
            })
            .child(login)
            .child(
                self.menu_action("manager", "会话管理器", cx)
                    .w_full()
                    .rounded(px(26.)),
            )
    }

    fn member_heading(&self, cx: &Context<Self>) -> Div {
        let colors = crate::appearance::Colors::get(cx);
        let profile = &self.home.account.profile;
        let mut avatar = h_flex().size(px(40.)).rounded_full().justify_center().bg(colors.muted)
            .shadow(vec![BoxShadow::new(px(0.),px(0.),colors.primary.opacity(0.05)).spread_radius(px(4.))]);
        avatar = match &self.home.account.avatar {
            Some(p) => avatar.child(img(p.clone()).size_full().rounded_full()),
            None => avatar.child(text(
                profile.display().chars().next().unwrap_or('I').to_string(),
            )),
        };
        let name = self.account_identity(cx);
        let close = colors
            .button(
                "account-menu-close",
                "关闭",
                Icon::from(IconName::X).size(px(14.)),
            )
            .size(px(24.))
            .flex_shrink_0()
            .self_start()
            .on_click(cx.listener(|s, _, w, cx| s.dismiss_account_menu(w, cx)));
        h_flex()
            .gap(px(12.))
            .px(px(16.))
            .pt(px(20.))
            .pb(px(16.))
            .child(avatar)
            .child(name)
            .child(close)
    }
    fn member_shortcuts(&self, cx: &Context<Self>) -> Div {
        use iyw_claw_lib::brand::policy::visible;
        let colors = crate::appearance::Colors::get(cx);
        let mut grid = div().grid().grid_cols(2).gap_2().px_4().py_3();
        for (key, label, icon) in [
            ("appearance", "设置", IconName::Settings),
            ("usage", "使用统计", IconName::ChartNoAxesCombined),
            ("connectors", "连接器", IconName::Plug),
            ("user-memory", "个人记忆", IconName::Brain),
        ] {
            if !visible("settings") || (key != "appearance" && !visible(&format!("settings.{key}")))
                || key == "connectors" && !visible("skills") {continue;}
            grid = grid.child(
                Button::new(key)
                    .accessibility_label(label)
                    .flex()
                    .items_center()
                    .justify_start()
                    .h(px(54.))
                    .w_full()
                    .px(px(10.))
                    .gap(px(8.))
                    .rounded(px(14.))
                    .min_w_0()
                    .border_1().border_color(transparent_black())
                    .bg(colors.muted.opacity(0.25))
                    .text_xs()
                    .focus_visible(move|v|v.border_color(colors.primary))
                    .hover(move |s| s.bg(colors.primary.opacity(0.05)).border_color(colors.primary.opacity(0.1)))
                    .child(h_flex().size(px(28.)).flex_shrink_0().justify_center()
                        .rounded(px(8.)).bg(colors.primary.opacity(0.05))
                        .child(Icon::from(icon).size(px(14.)).text_color(colors.primary)))
                    .child(div().min_w_0().truncate().child(text(label)))
                    .on_click(cx.listener(move |s, _, w, cx| s.account_menu_action(key, w, cx))),
            );
        }
        grid
    }
    fn menu_member(&self, cx: &Context<Self>) -> Div {
        let colors = crate::appearance::Colors::get(cx);
        v_flex()
            .child(self.member_heading(cx))
            .child(self.balance_card(cx))
            .child(self.member_shortcuts(cx))
            .when(iyw_claw_lib::brand::policy::visible("settings") && iyw_claw_lib::brand::policy::visible("settings.appearance"),
                |v| v.child(self.account_theme_row(cx)))
            .child(
                h_flex().border_t_1().border_color(colors.border).p_2().flex_wrap().gap_1()
                    .child(div().flex_1().min_w_0().px_1().text_size(px(10.)).text_color(colors.muted_fg)
                        .child(format!("v{}", crate::update_dialog::release::current_version())))
                    .child(self.menu_action("manager", "会话管理器", cx).h_7().px_2().text_size(px(11.)))
                    .when(iyw_claw_lib::brand::policy::visible("updates"), |row| {
                        row.child(self.menu_action("system", crate::update_dialog::message("checkUpdate"), cx)
                            .h_7().px_2().text_size(px(11.)))
                    }),
            )
            .child(
                self.menu_action("logout", "退出登录", cx)
                    .mx(px(12.))
                    .mb(px(12.))
                    .h(px(36.))
                    .justify_start()
                    .disabled(self.home.account.refreshing.is_some())
                    .text_color(rgb(0xc1272d))
                    .border_1()
                    .rounded(px(14.)),
            )
    }

    pub(super) fn account_menu_contents(&self, width: f32, cx: &Context<Self>) -> Div {
        let colors = crate::appearance::Colors::get(cx);
        let mut panel = v_flex()
            .w(px(width))
            .rounded(px(18.))
            .bg(colors.panel)
            .text_color(colors.foreground)
            .border_1()
            .border_color(colors.border.opacity(0.8))
            .shadow_xl()
            .occlude()
            .font(font());
        if self.home.account.profile.logged_in {
            if let Some(error) = &self.home.account.error {
                panel = panel.child(
                    div()
                        .p_3()
                        .text_xs()
                        .text_color(rgb(0xe7000b))
                        .child(text(error.clone())),
                );
            }
            panel.child(self.menu_member(cx))
        } else {
            panel.child(self.menu_guest(cx))
        }
    }
}

#[path = "account_menu_balance.rs"]
mod balance;
#[path = "account_menu_details.rs"]
mod details;
