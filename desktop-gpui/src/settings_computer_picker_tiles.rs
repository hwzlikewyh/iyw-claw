use super::*;
impl Picker {
    pub(super) fn levels(
        &self,
        (id, level, disabled): (String, String, bool),
        change: impl Fn(&mut Self, &str, &mut Context<Self>) + 'static,
        cx: &Context<Self>,
    ) -> Div {
        let c = Colors::get(cx);
        let change = std::rc::Rc::new(change);
        div()
            .grid()
            .grid_cols(3)
            .gap_0p5()
            .rounded_full()
            .bg(c.muted)
            .p_0p5()
            .children(
                [
                    ("none", "levelNone"),
                    ("read", "levelRead"),
                    ("control", "levelControl"),
                ]
                .map(|(value, caption)| {
                    let active = level == value;
                    let change = change.clone();
                    gpui_kit::base::Button::new(SharedString::from(format!("{id}-{value}")))
                        .accessibility_label(label(&["picker", caption]))
                        .selected(active)
                        .disabled(disabled)
                        .h_6()
                        .min_w_0()
                        .px_1p5()
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(rems(0.625))
                        .line_height(rems(0.875))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.muted_fg)
                        .when(active, |b| {
                            b.bg(c.background).text_color(c.foreground).shadow_sm()
                        })
                        .when(active && value != "none", |b| {
                            b.bg(if value == "read" {
                                rgb(0x7c3aed)
                            } else {
                                rgb(0xdc2626)
                            })
                            .text_color(white())
                        })
                        .when(!active, |b| {
                            b.hover(move |s| {
                                s.bg(c.background.opacity(0.6)).text_color(c.foreground)
                            })
                        })
                        .child(label(&["picker", caption]))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if !active {
                                change(s, value, cx);
                            }
                        }))
                }),
            )
    }
    pub(super) fn window_tile(&self, window: &Value, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let id = window["targetId"].as_str().unwrap_or_default().to_owned();
        let shared = self.shared(window);
        let level = shared["level"].as_str().unwrap_or("none");
        let via_app = shared["wholeApp"] == true;
        let via_screen = shared["wholeScreen"] == true;
        let target = id.clone();
        let levels = self.levels(
            (
                id.clone(),
                level.into(),
                self.busy || self.screen_level() != "none" || via_app || via_screen,
            ),
            move |s, level, cx| {
                s.run(
                    (
                        "computer_share_window",
                        json!({"targetId":target,"level":level}),
                    ),
                    cx,
                );
            },
            cx,
        );
        let image = self.images.get(&id);
        let preview = div()
            .relative()
            .h(rems(7.3125))
            .w_full()
            .bg(c.muted.opacity(0.6))
            .child(
                h_flex()
                    .size_full()
                    .justify_center()
                    .p_2()
                    .child(match image {
                        Some(Some(image)) => img(image.clone())
                            .size_full()
                            .object_fit(ObjectFit::Contain)
                            .rounded(px(3.))
                            .into_any_element(),
                        _ => Icon::from(if image.is_none() {
                            IconName::LoaderCircle
                        } else {
                            IconName::AppWindow
                        })
                        .size_6()
                        .text_color(c.muted_fg.opacity(0.5))
                        .into_any_element(),
                    }),
            )
            .when(
                window["minimized"] == true || window["hidden"] == true,
                |v| {
                    v.child(
                        badge(
                            &label(&[
                                "picker",
                                if window["minimized"] == true {
                                    "minimized"
                                } else {
                                    "hidden"
                                },
                            ]),
                            cx,
                        )
                        .absolute()
                        .top_2()
                        .left_2(),
                    )
                },
            )
            .when(via_app || via_screen, |v| {
                v.child(
                    badge(
                        &label(&["picker", if via_screen { "viaScreen" } else { "viaApp" }]),
                        cx,
                    )
                    .absolute()
                    .top_2()
                    .right_2(),
                )
            });
        let app = window["appName"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| label(&["picker", "unnamedApp"]));
        let title = window["title"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| label(&["picker", "untitled"]));
        v_flex()
            .min_w_0()
            .rounded(rems(1.125))
            .border_1()
            .border_color(level_color(level, c.border))
            .bg(c.panel)
            .overflow_hidden()
            .child(preview)
            .child(
                v_flex()
                    .flex_1()
                    .gap_2()
                    .px_2p5()
                    .pt_2()
                    .pb_2p5()
                    .border_t_1()
                    .border_color(c.border)
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_xs()
                                    .line_height(rems(1.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(app),
                            )
                            .child(
                                div()
                                    .text_size(rems(0.625))
                                    .line_height(rems(0.875))
                                    .text_color(c.muted_fg)
                                    .truncate()
                                    .child(title),
                            ),
                    )
                    .child(levels),
            )
    }
    pub(super) fn screen_card(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let level = self.screen_level();
        h_flex()
            .flex_wrap()
            .gap_x_3()
            .gap_y_2()
            .px_3()
            .py_2p5()
            .rounded(rems(1.125))
            .border_1()
            .border_color(level_color(level, c.border))
            .bg(c.panel)
            .child(
                Icon::from(IconName::ScreenShare)
                    .size_4()
                    .text_color(c.muted_fg),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .text_xs()
                            .line_height(rems(1.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(label(&["picker", "screenTitle"])),
                    )
                    .child(
                        form::status(&label(&["picker", "screenHint"]), false, cx)
                            .text_size(rems(0.625))
                            .line_height(rems(0.875)),
                    ),
            )
            .child(div().w(rems(12.)).child(self.levels(
                ("screen-share".into(), level.into(), self.busy),
                |s, level, cx| s.run(("computer_share_screen", json!({"level":level})), cx),
                cx,
            )))
    }
}
fn level_color(level: &str, fallback: Hsla) -> Hsla {
    match level {
        "read" => Hsla::from(rgb(0x8b5cf6)).opacity(0.7),
        "control" => Hsla::from(rgb(0xef4444)).opacity(0.7),
        _ => fallback,
    }
}
fn badge(text: &str, cx: &App) -> Div {
    let c = Colors::get(cx);
    div()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(c.background.opacity(0.85))
        .text_size(rems(0.625))
        .line_height(rems(0.875))
        .text_color(c.muted_fg)
        .child(text.to_owned())
}
