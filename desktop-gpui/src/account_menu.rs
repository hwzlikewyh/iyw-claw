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
            .disabled(!self.home.account.checked || self.home.account.refreshing)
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
                if !self.home.account.checked || self.home.account.refreshing {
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

    fn balance_card(&self, cx: &Context<Self>) -> Div {
        let colors = crate::appearance::Colors::get(cx);
        let profile = &self.home.account.profile;
        let refresh = Button::new("refresh-points")
            .accessibility_label("刷新点数")
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new("刷新点数").build(w, cx))
            .flex()
            .items_center()
            .justify_center()
            .size(px(24.))
            .rounded(px(10.))
            .hover(move |v| v.bg(colors.primary.opacity(0.12)))
            .focus_visible(move |v| v.bg(colors.primary.opacity(0.12)))
            .child(Icon::from(IconName::RefreshCw).size(px(12.)))
            .disabled(self.home.account.refreshing)
            .on_click(cx.listener(|s, _, w, cx| s.refresh_account(w, cx)));
        v_flex()
            .mx(px(16.))
            .mb(px(8.))
            .p(px(16.))
            .rounded(px(18.))
            .border_1()
            .border_color(colors.primary.opacity(0.10))
            .bg(colors.background.blend(colors.primary.opacity(0.035)))
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(colors.muted_fg)
                            .child(text(if profile.points_stale {
                                "最近一次确认的点数"
                            } else {
                                "可用点数"
                            })),
                    )
                    .child(refresh),
            )
            .child(
                h_flex()
                    .mt(px(8.))
                    .items_baseline()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(29.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(profile.points()),
                    )
                    .child(div().text_size(px(10.)).text_color(colors.muted_fg).child(text("点"))),
            )
            .child(
                h_flex()
                    .mt(px(12.))
                    .pt(px(12.))
                    .border_t_1()
                    .border_color(colors.border)
                    .justify_between()
                    .child(
                        div().text_size(px(10.)).child(text(
                            profile
                                .org_name
                                .clone()
                                .unwrap_or_else(|| "个人空间".into()),
                        )),
                    )
                    .child(
                        self.menu_action("account", "账户资料", cx)
                            .h(px(20.))
                            .text_size(px(10.))
                            .text_color(colors.primary),
                    ),
            )
            .when_some(profile.balance_expiry_time.clone(), |s, expiry| {
                s.child(
                    div()
                        .mt_2()
                        .text_size(px(10.))
                        .child(text(format!("到期时间：{expiry}"))),
                )
            })
    }

    fn menu_member(&self, cx: &Context<Self>) -> Div {
        let colors = crate::appearance::Colors::get(cx);
        let profile = &self.home.account.profile;
        let mut avatar = h_flex()
            .size(px(40.))
            .rounded_full()
            .justify_center()
            .bg(colors.muted);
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
        let header = h_flex()
            .gap(px(12.))
            .px(px(16.))
            .pt(px(20.))
            .pb(px(16.))
            .child(avatar)
            .child(name)
            .child(close);
        let mut grid = div()
            .grid()
            .grid_cols(2)
            .gap(px(8.))
            .px(px(16.))
            .py(px(12.));
        for (key, label, icon) in [
            ("appearance", "设置", IconName::Settings),
            ("usage", "使用统计", IconName::ChartNoAxesCombined),
            ("connectors", "连接器", IconName::Plug),
            ("user-memory", "个人记忆", IconName::Brain),
        ] {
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
        v_flex()
            .child(header)
            .child(self.balance_card(cx))
            .child(grid)
            .child(self.account_theme_row(cx))
            .child(
                h_flex()
                    .border_t_1()
                    .border_color(colors.border)
                    .px(px(8.))
                    .py(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(10.))
                            .child(crate::chrome::brand().trim_start_matches("原助理 ")),
                    )
                    .child(self.menu_action("manager", "会话管理器", cx))
                    .child(self.menu_action("system", "检查更新", cx)),
            )
            .child(
                self.menu_action("logout", "退出登录", cx)
                    .mx(px(12.))
                    .mb(px(12.))
                    .h(px(36.))
                    .justify_start()
                    .disabled(self.home.account.refreshing)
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

#[path = "account_menu_details.rs"]
mod details;
