use super::*;
use crate::native_language::count_label;
use gpui_kit::component::tooltip::Tooltip;

impl Picker {
    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let shareable = self.windows.iter().filter(|v| v["notGrantable"].is_null());
        let count = shareable
            .clone()
            .filter(|v| self.shared(v)["level"].as_str().is_some_and(|s| s != "none"))
            .count();
        let ids: Vec<_> = shareable
            .clone()
            .filter(|v| self.shared(v)["wholeApp"] != true)
            .filter_map(|v| v["targetId"].as_str().map(str::to_owned))
            .collect();
        let status = if self.loading {
            label(&["picker", "loading"])
        } else {
            count_label(&label(&["picker", "count"]), shareable.count())
        };
        let text = h_flex()
            .text_xs()
            .line_height(rems(1.))
            .text_color(c.muted_fg)
            .child(status)
            .when(count > 0, |v| {
                let shared = count_label(&label(&["picker", "sharedCount"]), count);
                v.child(
                    div()
                        .text_color(rgb(if c.dark { 0xa78bfa } else { 0x7c3aed }))
                        .child(format!(" · {shared}")),
                )
            });
        let buttons = h_flex()
            .flex_wrap()
            .gap_1p5()
            .when(count > 0 || self.screen_level() != "none", |v| {
                v.child(
                    Button::new("revoke-all-windows")
                        .danger()
                        .h_8()
                        .px_3()
                        .text_sm()
                        .rounded_full()
                        .label(label(&["picker", "stopSharingAll"]))
                        .disabled(self.changing() || self.loading)
                        .on_click(cx.listener(|s, _, _, cx| s.run(("computer_revoke_all", json!({})), cx))),
                )
            })
            .child(self.share_all(ids, cx))
            .child(
                Button::new("reload-shareable-windows")
                    .ghost()
                    .size_8()
                    .rounded_full()
                    .icon(Icon::from(IconName::RotateCw).size(px(14.)))
                    .accessibility_label(label(&["picker", "refresh"]))
                    .tooltip(label(&["picker", "refresh"]))
                    .disabled(self.loading || self.changing())
                    .on_click(cx.listener(|s, _, _, cx| s.load(true, cx))),
            );
        h_flex()
            .flex_wrap()
            .justify_between()
            .gap_2()
            .px_6()
            .pt_5()
            .pb_3()
            .child(text)
            .child(buttons)
    }

    fn share_all(&self, ids: Vec<String>, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let disabled = self.changing() || self.loading || self.screen_level() != "none" || ids.is_empty();
        let revision = (self.generation, self.state_revision);
        let bulk = self.pending.as_ref().is_some_and(|(key, _)| key == "bulk");
        Button::new("share-all-windows")
            .outline()
            .h_8()
            .px_3()
            .text_sm()
            .rounded_full()
            .icon(Icon::from(IconName::Layers).size(px(14.)))
            .loading(bulk)
            .dropdown_caret(true)
            .accessibility_label(label(&["picker", "shareAll"]))
            .label(label(&["picker", "shareAll"]))
            .disabled(disabled)
            .dropdown_menu(move |mut menu, _, _| {
                for (level, caption, icon) in [
                    ("read", "shareAllRead", IconName::Eye),
                    ("control", "shareAllControl", IconName::MousePointerClick),
                ] {
                    let (owner, ids) = (owner.clone(), ids.clone());
                    menu = menu.item(
                        PopupMenuItem::new(label(&["picker", caption]))
                            .icon(Icon::from(icon).size(px(14.)))
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |s, cx| {
                                    if disabled
                                        || revision != (s.generation, s.state_revision)
                                        || s.screen_level() != "none"
                                    {
                                        return;
                                    }
                                    s.run(
                                        ("computer_share_windows", json!({"targetIds":ids,"level":level})),
                                        cx,
                                    );
                                });
                            }),
                    );
                }
                menu
            })
    }

    fn groups(&self, columns: usize, cx: &Context<Self>) -> Div {
        let mut groups: Vec<(String, Vec<&Value>)> = vec![];
        for window in self.windows.iter().filter(|v| v["notGrantable"].is_null()) {
            let key = format!("{}:{}", window["pid"], window["appKey"]);
            if let Some((_, windows)) = groups.iter_mut().find(|(id, _)| *id == key) {
                windows.push(window);
            } else {
                groups.push((key, vec![window]));
            }
        }
        v_flex().gap_5().children(groups.into_iter().map(|(_, windows)| {
            let header = self.app_header(&windows, cx);
            v_flex().gap_2().child(header).child(
                div()
                    .grid()
                    .grid_cols(columns as u16)
                    .gap_3()
                    .children(windows.into_iter().map(|window| self.window_tile(window, cx))),
            )
        }))
    }

    fn app_header(&self, windows: &[&Value], cx: &Context<Self>) -> Div {
        let first = windows[0];
        let app = app_name(first);
        let state = windows
            .iter()
            .map(|w| self.shared(w))
            .find(|s| s["wholeApp"] == true);
        let level = state
            .and_then(|s| s["level"].as_str())
            .unwrap_or("none")
            .to_owned();
        let app_id = state.and_then(|s| s["appId"].as_str()).map(str::to_owned);
        let target = first["targetId"].as_str().unwrap_or_default().to_owned();
        let key = app_id.as_ref().unwrap_or(&target).clone();
        let disabled = self.changing() || self.loading || self.screen_level() != "none" || key.is_empty();
        let control = self.levels(
            (format!("app-{key}"), level, disabled),
            move |s, level, cx| {
                let target = app_id.is_none().then_some(&target);
                s.run(
                    (
                        "computer_share_app",
                        json!({"appId":app_id,"targetId":target,"level":level}),
                    ),
                    cx,
                );
            },
            cx,
        );
        let hint = label(&["picker", "wholeAppHint"]).replace("{app}", &app);
        let count = count_label(&label(&["picker", "count"]), windows.len());
        let c = Colors::get(cx);
        h_flex()
            .flex_wrap()
            .justify_between()
            .gap_x_3()
            .gap_y_1p5()
            .child(
                h_flex()
                    .min_w_0()
                    .gap_1()
                    .text_xs()
                    .line_height(rems(1.))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(app.clone()),
                    )
                    .child(div().text_color(c.muted_fg).child(format!("· {count}"))),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .id(SharedString::from(format!("app-hint-{}", first["targetId"])))
                            .text_size(rems(0.625))
                            .text_color(c.muted_fg)
                            .child(label(&["picker", "wholeApp"]))
                            .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("app-level-{}", first["targetId"])))
                            .role(Role::Group)
                            .aria_label(label(&["picker", "appLevelLabel"]).replace("{app}", &app))
                            .w(rems(12.))
                            .child(control),
                    ),
            )
    }
}

impl Render for Picker {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let rem = w.rem_size();
        let viewport = w.viewport_size();
        let width = (viewport.width - px(32.)).min(rem * 64.) - rem * 3.;
        let columns = ((f32::from(width / rem) + 0.75) / 13.75).floor().max(1.) as usize;
        let mut body = v_flex().w_full().flex_shrink_0().gap_4().px_6().pt_4().pb_6();
        if self.status["screenOffered"] == true || self.screen_level() != "none" {
            body = body.child(self.screen_card(cx));
        }
        if self.loading {
            body = body.child(layout::skeletons(columns, c, (w, cx)));
        } else if self.windows.iter().any(|v| v["notGrantable"].is_null()) {
            body = body.child(self.groups(columns, cx));
        } else if self.error.is_none() {
            body = body.child(layout::empty(self.windows.is_empty(), c));
        }
        if !self.loading {
            body = body.child(self.unshareable(cx));
        }
        let cap = (viewport.height - px(36.)).min(rem * 52.).max(px(1.));
        let scroll = div()
            .id("computer-window-picker-scroll")
            .min_h_0()
            .flex_1()
            .w_full()
            .overflow_y_scroll()
            .border_t_1()
            .border_color(c.border)
            .child(body);
        v_flex()
            .relative()
            .min_w_0()
            .min_h_0()
            .h(cap)
            .max_h_full()
            .overflow_hidden()
            .child(layout::header(c))
            .child(self.toolbar(cx).flex_shrink_0())
            .children(self.alerts(cx))
            .child(scroll)
            .when(!self.changing(), |v| v.child(Metrics::new(1., cx).close()))
    }
}
