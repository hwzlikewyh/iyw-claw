use super::*;
use crate::selector_data::Setting;
use gpui_kit::component::{Icon, IconName};

impl ModelPicker {
    pub(super) fn model_settings(&self, model: &Model, cx: &App) -> Vec<Setting> {
        let Some(owner) = self.owner.upgrade() else {
            return Vec::new();
        };
        let workspace = owner.read(cx);
        let choice =
            workspace
                .controls
                .model_choice(&self.scope, &model.id, workspace.selector_selection());
        workspace.controls.behavior(&self.scope, model, &choice)
    }

    pub(super) fn details(&self, model: &Model, cx: &mut Context<Self>) -> Div {
        let colors = Colors::get(cx);
        let settings = self.model_settings(model, cx);
        let mut card = surface(colors)
            .w(rems(15.))
            .p_2()
            .child(
                v_flex()
                    .px_2()
                    .pt_1()
                    .pb_3()
                    .gap_1()
                    .border_b_1()
                    .border_color(colors.primary.opacity(0.1))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child(model.name.clone()),
                    )
                    .when(!model.description.is_empty(), |s| {
                        s.child(
                            div()
                                .text_xs()
                                .line_height(px(20.))
                                .text_color(colors.muted_fg)
                                .child(model.description.clone()),
                        )
                    }),
            )
            .when_some(model.multiplier, |s, n| {
                s.child(
                    h_flex()
                        .px_2()
                        .py(px(10.))
                        .justify_between()
                        .text_sm()
                        .child("消耗倍率")
                        .child(
                            div()
                                .whitespace_nowrap()
                                .text_xs()
                                .text_color(colors.muted_fg)
                                .child(crate::model_picker_format::multiplier(n)),
                        ),
                )
            });
        if !settings.iter().any(|s| s.id == "context_window") {
            if let Some(max) = model.limits["context_window"].as_u64() {
                card = card.child(
                    h_flex()
                        .px_2()
                        .py_2()
                        .justify_between()
                        .text_sm()
                        .child("上下文窗口")
                        .child(crate::selector_limits::tokens(max)),
                );
            }
        }
        for setting in settings {
            let key = setting.id.clone();
            let hovered = key.clone();
            let active = self.behavior.as_ref() == Some(&key);
            let value = setting
                .options
                .iter()
                .find(|o| o.id == setting.current)
                .map(|o| o.name.as_str())
                .unwrap_or(&setting.current);
            card = card.child(
                Button::new(SharedString::from(format!("behavior:{key}")))
                    .accessibility_label(setting.label.clone())
                    .flex()
                    .items_center()
                    .w_full()
                    .gap_2()
                    .px_2()
                    .py_2()
                    .rounded(px(8.))
                    .text_sm()
                    .disabled(setting.options.len() < 2)
                    .when(active, |s| s.bg(colors.muted))
                    .child(div().min_w_0().flex_1().child(setting.label))
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.muted_fg)
                            .child(value.to_owned()),
                    )
                    .when(setting.options.len() > 1, |s| {
                        s.child(Icon::new(IconName::ChevronRight).size(rems(0.875)))
                    })
                    .on_hover(cx.listener(move |s, over, _, cx| {
                        if *over && s.behavior.as_ref() != Some(&hovered) {
                            s.behavior = Some(hovered.clone());
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.behavior = Some(key.clone());
                        cx.notify();
                    })),
            );
        }
        card
    }

    pub(super) fn values(&self, model: &Model, cx: &mut Context<Self>) -> Option<Div> {
        let setting = self
            .model_settings(model, cx)
            .into_iter()
            .find(|s| Some(&s.id) == self.behavior.as_ref())?;
        let colors = Colors::get(cx);
        let mut card = surface(colors).w(rems(11.)).p_1().child(
            div()
                .px_2()
                .py(px(6.))
                .text_xs()
                .text_color(colors.muted_fg)
                .child(setting.label),
        );
        for value in setting.options {
            let (id, chosen, model_id) = (setting.id.clone(), value.id.clone(), model.id.clone());
            card = card.child(
                Button::new(SharedString::from(format!("behavior-value:{chosen}")))
                    .accessibility_label(value.name.clone())
                    .flex()
                    .items_start()
                    .w_full()
                    .px_2()
                    .py_2()
                    .gap_2()
                    .rounded(px(10.))
                    .text_sm()
                    .hover(move |s| s.bg(colors.muted))
                    .when(chosen == setting.current, |s| {
                        s.bg(colors.primary.opacity(0.1))
                    })
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .child(value.name)
                            .when_some(value.description, |s, d| {
                                s.child(div().text_xs().text_color(colors.muted_fg).child(d))
                            }),
                    )
                    .when(chosen == setting.current, |s| {
                        s.child(
                            Icon::new(IconName::Check)
                                .size(px(16.))
                                .text_color(colors.primary),
                        )
                    })
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.choose_behavior(model_id.clone(), (id.clone(), chosen.clone()), w, cx)
                    })),
            );
        }
        let hint = match setting.id.as_str() {
            "context_window" => {
                Some("当前回复结束后应用，按所选窗口自动压缩历史，并为输出预留空间。")
            }
            "compaction_threshold" => Some(
                "当前回复结束后应用。可选比例由后台配置，按所选上下文窗口计算，并为输出预留空间。",
            ),
            _ => None,
        };
        Some(card.when_some(hint, |s, h| {
            s.child(
                div()
                    .border_t_1()
                    .border_color(colors.border)
                    .px_2()
                    .py_2()
                    .text_xs()
                    .line_height(px(20.))
                    .text_color(colors.muted_fg)
                    .child(h),
            )
        }))
    }

    pub(super) fn choose_behavior(
        &self,
        model: String,
        option: (String, String),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (owner, scope, popup) = (self.owner.clone(), self.scope.clone(), self.popup.clone());
        w.defer(cx, move |w, cx| {
            let _ = popup.update(cx, |p, cx| p.dismiss(w, cx));
            let _ = owner.update(cx, |s, cx| {
                if s.selector_scope() == scope {
                    s.set_model_behavior(model, option, cx);
                }
            });
        });
    }
}
pub(super) fn surface(colors: Colors) -> Div {
    v_flex()
        .min_w_0()
        .rounded(px(18.))
        .border_1()
        .border_color(colors.primary.opacity(0.1))
        .bg(colors.panel)
        .text_color(colors.foreground)
        .shadow(vec![
            BoxShadow::new(px(0.), px(10.), black().opacity(0.12)).blur_radius(px(18.))
        ])
}
