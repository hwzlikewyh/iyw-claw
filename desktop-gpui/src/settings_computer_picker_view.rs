use super::*;
impl Picker {
    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let shareable: Vec<_> = self
            .windows
            .iter()
            .filter(|v| v["notGrantable"].is_null())
            .collect();
        let count = shareable
            .iter()
            .filter(|v| {
                self.shared(v)["level"]
                    .as_str()
                    .is_some_and(|s| s != "none")
            })
            .count();
        let ids: Vec<_> = shareable
            .iter()
            .filter(|w| self.shared(w)["wholeApp"] != true)
            .map(|v| v["targetId"].clone())
            .collect();
        let owner = cx.weak_entity();
        let bulk = Button::new("share-all-windows")
            .outline()
            .h_8()
            .px_3()
            .text_sm()
            .rounded(px(26.))
            .icon(IconName::Layers)
            .label(label(&["picker", "shareAll"]))
            .disabled(self.busy || self.screen_level() != "none" || shareable.is_empty())
            .dropdown_menu(move |mut menu, _, _| {
                for (level, caption) in [("read", "shareAllRead"), ("control", "shareAllControl")] {
                    let (owner, ids) = (owner.clone(), ids.clone());
                    menu = menu.item(PopupMenuItem::new(label(&["picker", caption])).on_click(
                        move |_, _, cx| {
                            let _ = owner.update(cx, |s, cx| {
                                s.run(
                                    (
                                        "computer_share_windows",
                                        json!({"targetIds":ids,"level":level}),
                                    ),
                                    cx,
                                )
                            });
                        },
                    ));
                }
                menu
            });
        h_flex()
            .flex_wrap()
            .justify_between()
            .gap_2()
            .child(
                h_flex()
                    .text_xs()
                    .line_height(rems(1.))
                    .child(if self.loading {
                        label(&["picker", "loading"])
                    } else {
                        label(&["picker", "count"]).replace("{count}", &shareable.len().to_string())
                    })
                    .when(count > 0, |v| {
                        v.child(
                            div().text_color(rgb(0x7c3aed)).child(format!(
                                " · {}",
                                label(&["picker", "sharedCount"])
                                    .replace("{count}", &count.to_string())
                            )),
                        )
                    }),
            )
            .child(
                h_flex()
                    .gap_1p5()
                    .when(count > 0, |v| {
                        v.child(
                            Button::new("revoke-all-windows")
                                .danger()
                                .h_8()
                                .px_3()
                                .text_sm()
                                .rounded(px(26.))
                                .label(label(&["picker", "stopSharingAll"]))
                                .disabled(self.busy)
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.run(("computer_revoke_all", json!({})), cx)
                                })),
                        )
                    })
                    .child(bulk)
                    .child(
                        Button::new("reload-shareable-windows")
                            .ghost()
                            .size_8()
                            .rounded(px(26.))
                            .icon(IconName::RotateCw)
                            .accessibility_label(label(&["picker", "refresh"]))
                            .disabled(self.loading)
                            .on_click(cx.listener(|s, _, _, cx| s.load(true, cx))),
                    ),
            )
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
        let mut list = v_flex().gap_5();
        for (key, windows) in groups {
            let first = windows[0];
            let app = first["appName"].as_str().unwrap_or_default().to_owned();
            let state = windows
                .iter()
                .map(|w| self.shared(w))
                .find(|s| s["wholeApp"] == true);
            let level = state
                .and_then(|s| s["level"].as_str())
                .unwrap_or("none")
                .to_owned();
            let app_id = state.and_then(|s| s["appId"].as_str()).map(str::to_owned);
            let target = first["targetId"].clone();
            let control=self.levels((format!("app-{key}"),level,self.busy || self.screen_level()!="none"),move|s,level,cx|{
                s.run(("computer_share_app",json!({"appId":app_id,"targetId":if app_id.is_none(){target.clone()}else{Value::Null},"level":level})),cx);
            },cx);
            list = list.child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .flex_wrap()
                            .justify_between()
                            .gap_x_3()
                            .gap_y_1p5()
                            .child(
                                div()
                                    .text_xs()
                                    .line_height(rems(1.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(format!(
                                        "{app} · {}",
                                        label(&["picker", "count"])
                                            .replace("{count}", &windows.len().to_string())
                                    )),
                            )
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        form::status(&label(&["picker", "wholeApp"]), false, cx)
                                            .text_size(rems(0.625)),
                                    )
                                    .child(div().w(rems(12.)).child(control)),
                            ),
                    )
                    .child(
                        div().grid().grid_cols(columns as u16).gap_3().children(
                            windows
                                .into_iter()
                                .map(|window| self.window_tile(window, cx)),
                        ),
                    ),
            );
        }
        list
    }

}
impl Render for Picker {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = (f32::from(w.viewport_size().width) - 80.).min(976.);
        let columns = ((width + 12.) / 220.).floor().max(1.) as usize;
        let mut body = v_flex().gap_4();
        if self.status["screenOffered"] == true || self.screen_level() != "none" {
            body = body.child(self.screen_card(cx));
        }
        if !self.loading && self.windows.iter().all(|v| !v["notGrantable"].is_null()) {
            body = body.child(
                v_flex()
                    .gap_2()
                    .px_6()
                    .py_10()
                    .items_center()
                    .justify_center()
                    .border_1()
                    .border_color(Colors::get(cx).border)
                    .rounded(rems(1.125))
                    .child(Icon::from(IconName::AppWindow).size_6())
                    .child(label(&[
                        "picker",
                        if self.windows.is_empty() {
                            "empty"
                        } else {
                            "noneShareable"
                        },
                    ])),
            );
        } else {
            body = body.child(self.groups(columns, cx));
        }
        body = body.child(self.unshareable(cx));
        v_flex()
            .gap_4()
            .child(form::status(&label(&["picker", "description"]), false, cx).text_sm())
            .child(self.toolbar(cx))
            .children(
                self.error
                    .as_ref()
                    .map(|e| form::status(e, true, cx).text_xs()),
            )
            .when(!self.notice.is_empty(), |v| {
                v.child(form::status(&self.notice, false, cx).text_xs())
            })
            .child(
                div()
                    .id("computer-window-picker-scroll")
                    .max_h((w.viewport_size().height - px(260.)).max(px(160.)))
                    .overflow_y_scroll()
                    .child(body),
            )
    }
}
