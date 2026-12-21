use super::*;
use gpui_kit::base::ElementExt;
use gpui_kit::component::tooltip::Tooltip;
impl Picker {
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
                self.changing()
                    || self.loading
                    || id.is_empty()
                    || self.screen_level() != "none"
                    || via_app
                    || via_screen,
            ),
            move |s, level, cx| {
                s.run(
                    ("computer_share_window", json!({"targetId":target,"level":level})),
                    cx,
                );
            },
            cx,
        );
        let hidden = window["minimized"] == true || window["hidden"] == true;
        let image = self.images.get(&id);
        let preview = div()
            .id(SharedString::from(format!("thumbnail-{id}")))
            .relative()
            .aspect_ratio(16. / 9.)
            .when(!hidden && image.is_none() && !id.is_empty(), |v| {
                let (owner, key, generation) = (cx.weak_entity(), id.clone(), self.generation);
                v.on_prepaint(move |bounds, w, cx| {
                    if w.is_visible() && w.content_mask().bounds.intersects(&bounds) {
                        let _ = owner.update(cx, |s, cx| {
                            if s.generation == generation {
                                s.request_thumbnail(&key, cx);
                            }
                        });
                    }
                })
            })
            .w_full()
            .bg(c.muted.opacity(0.6))
            .child(
                h_flex().size_full().justify_center().p_2().child(match image {
                    Some(Some(image)) => img(image.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain)
                        .rounded(px(3.))
                        .into_any_element(),
                    None if !hidden => crate::running_badge::spinner(
                        px(16.),
                        c.muted_fg,
                        crate::running_badge::SESSION_PERIOD,
                    )
                    .into_any_element(),
                    _ => Icon::from(IconName::AppWindow)
                        .size_6()
                        .text_color(c.muted_fg.opacity(0.5))
                        .into_any_element(),
                }),
            )
            .when(hidden, |v| {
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
            })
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
        let app = app_name(window);
        let group = label(&["picker", "levelLabel"]).replace("{app}", &app);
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
            .when(level == "none", |v| {
                v.hover(move |s| s.border_color(c.foreground.opacity(0.2)))
            })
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
                                    .id(SharedString::from(format!("tile-app-{id}")))
                                    .tooltip({
                                        let hint = app.clone();
                                        move |w, cx| Tooltip::new(hint.clone()).build(w, cx)
                                    })
                                    .child(app),
                            )
                            .child(
                                div()
                                    .text_size(rems(0.625))
                                    .line_height(rems(0.875))
                                    .text_color(c.muted_fg)
                                    .truncate()
                                    .id(SharedString::from(format!("tile-title-{id}")))
                                    .tooltip({
                                        let hint = title.clone();
                                        move |w, cx| Tooltip::new(hint.clone()).build(w, cx)
                                    })
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("tile-level-{id}")))
                            .role(Role::Group)
                            .aria_label(group)
                            .child(levels),
                    ),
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
            .child(Icon::from(IconName::ScreenShare).size_4().text_color(c.muted_fg))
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
            .child(
                div()
                    .id("screen-level")
                    .role(Role::Group)
                    .aria_label(label(&["picker", "screenLevelLabel"]))
                    .w(rems(12.))
                    .child(self.levels(
                        (
                            "screen-share".into(),
                            level.into(),
                            self.changing() || self.loading,
                        ),
                        |s, level, cx| s.run(("computer_share_screen", json!({"level":level})), cx),
                        cx,
                    )),
            )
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
        .shadow_sm()
        .text_size(rems(0.625))
        .line_height(rems(0.875))
        .text_color(c.muted_fg)
        .child(text.to_owned())
}
