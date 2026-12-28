use super::*;
use crate::appearance::Colors;

fn label(section: &str, key: &str) -> &'static str {
    let messages = crate::native_language::active_catalog();
    let scope = match section {
        "pointsGate" => &messages["Folder"]["conversation"]["pointsGate"],
        other => &messages[other],
    };
    scope[key].as_str().unwrap_or_default()
}

fn confirmed(profile: &Profile) -> Option<f64> {
    profile.balance_points.filter(|n| n.is_finite() && *n >= 0.)
}

fn balance_title(profile: &Profile) -> &'static str {
    if !profile.points_stale {
        label("AccountFlow", "availablePoints")
    } else if confirmed(profile).is_some() {
        label("AccountFlow", "lastConfirmedPoints")
    } else {
        label("pointsGate", "unknownTitle")
    }
}

fn status(profile: &Profile, c: Colors) -> impl IntoElement {
    let (section, title, hint) = match confirmed(profile) {
        None => ("pointsGate", "unknownTitle", "unknownDescription"),
        Some(value) if value > 0. => ("AccountFlow", "pointsStale", "pointsCacheHint"),
        _ => ("pointsGate", "insufficientTitle", "insufficientDescription"),
    };
    h_flex()
        .id("account-points-status")
        .role(Role::Status)
        .items_start()
        .gap_2()
        .px_3()
        .py_2p5()
        .rounded(px(14.))
        .border_1()
        .border_color(c.border.opacity(0.6))
        .bg(c.muted.opacity(0.3))
        .text_size(px(11.))
        .line_height(px(18.))
        .text_color(c.muted_fg)
        .child(
            Icon::from(IconName::CircleAlert)
                .size_3p5()
                .flex_shrink_0()
                .mt_0p5(),
        )
        .child(
            v_flex()
                .min_w_0()
                .flex_1()
                .gap_0p5()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(text(label(section, title))),
                )
                .child(div().child(text(label(section, hint)))),
        )
}

fn balance_value(p: &Profile, c: Colors) -> Div {
    let value = confirmed(p).map_or_else(
        || label("SidebarAccount", "balanceUnknown").to_owned(),
        |n| format!("{n:.2}"),
    );
    h_flex()
        .mt_2()
        .items_baseline()
        .gap_1p5()
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(29.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(value),
        )
        .child(
            div()
                .text_size(px(10.))
                .text_color(c.muted_fg)
                .child(text(label("AccountFlow", "pointsUnit"))),
        )
}

fn space_name(p: &Profile) -> String {
    p.org_name
        .as_deref()
        .filter(|x| !x.is_empty())
        .unwrap_or_else(|| label("AccountFlow", "personalSpace"))
        .to_owned()
}

impl Workspace {
    pub(super) fn balance_card(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let p = &self.home.account.profile;
        let title = div()
            .text_size(px(11.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(c.muted_fg)
            .child(text(balance_title(p)));
        let card = v_flex()
            .p_4()
            .rounded(px(18.))
            .border_1()
            .border_color(c.primary.opacity(0.1))
            .bg(linear_gradient(
                135.,
                linear_color_stop(c.background.blend(c.primary.opacity(0.07)), 0.),
                linear_color_stop(c.background, 1.),
            ))
            .child(
                h_flex()
                    .justify_between()
                    .child(title)
                    .child(self.balance_refresh(cx)),
            )
            .child(balance_value(p, c))
            .child(self.balance_space(cx))
            .when_some(
                p.balance_expiry_time.as_ref().filter(|v| !v.is_empty()),
                |card, time| {
                    card.child(
                        div()
                            .mt_2()
                            .text_size(px(10.))
                            .text_color(c.muted_fg)
                            .child(text(format!(
                                "{}: {time}",
                                label("SidebarAccount", "balanceExpiry")
                            ))),
                    )
                },
            );
        v_flex()
            .mx_4()
            .mb_2()
            .gap_3()
            .child(card)
            .when(p.points_stale, |v| v.child(status(p, c)))
    }

    fn balance_refresh(&self, cx: &Context<Self>) -> Button {
        let c = Colors::get(cx);
        let refresh = label("SidebarAccount", "refreshBalance");
        let loading = self.home.account.refreshing.is_some();
        let glyph = if loading {
            crate::running_badge::spinner(px(12.), c.muted_fg, crate::running_badge::SESSION_PERIOD)
                .into_any_element()
        } else {
            Icon::from(IconName::RefreshCw).size_3().into_any_element()
        };
        Button::new("refresh-points")
            .accessibility_label(refresh)
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(refresh).build(w, cx))
            .flex()
            .items_center()
            .justify_center()
            .size_6()
            .rounded(px(10.))
            .text_color(c.muted_fg)
            .hover(move |v| v.bg(c.primary.opacity(0.12)))
            .focus_visible(move |v| v.bg(c.primary.opacity(0.12)))
            .disabled(loading || !self.home.account.checked)
            .child(glyph)
            .on_click(cx.listener(|s, _, w, cx| s.refresh_account(w, cx)))
    }

    fn balance_space(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let name = space_name(&self.home.account.profile);
        let profile = label("SidebarDesign", "accountProfile");
        h_flex()
            .min_w_0()
            .mt_3()
            .pt_3()
            .gap_3()
            .border_t_1()
            .border_color(c.primary.opacity(0.08))
            .justify_between()
            .text_size(px(10.))
            .child(
                h_flex()
                    .min_w_0()
                    .flex_1()
                    .gap_1p5()
                    .text_color(c.muted_fg)
                    .child(Icon::from(IconName::Building2).size_3().flex_shrink_0())
                    .child(
                        div()
                            .id("points-space")
                            .truncate()
                            .child(text(name.clone()))
                            .tooltip(move |w, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(name.clone())
                                    .build(w, cx)
                            }),
                    ),
            )
            .child(
                Button::new("account")
                    .accessibility_label(profile)
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_0p5()
                    .text_color(c.primary_text())
                    .hover(move |v| v.text_color(c.primary))
                    .focus_visible(move |v| v.underline())
                    .child(text(profile))
                    .child(Icon::from(IconName::ArrowUpRight).size_2p5())
                    .on_click(cx.listener(|s, _, w, cx| s.account_menu_action("account", w, cx))),
            )
    }
}
