use crate::{appearance::Colors, selector_data::Setting, workspace::Workspace};
use gpui_kit::{
    base::Button,
    component::{
        button::{Button as Trigger, ButtonVariants},
        h_flex,
        popover::{Popover, PopoverState},
        v_flex, Disableable,
    },
    prelude::FluentBuilder,
    *,
};

impl Workspace {
    pub(super) fn compact_selectors(&self, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let source = owner.clone();
        let scope = self.selector_scope();
        let trigger = Trigger::new("compact-session-trigger")
            .ghost()
            .size(px(24.))
            .accessibility_label("智能体设置")
            .tooltip("智能体设置")
            .disabled(self.pending || self.busy || self.controls.saving.is_some())
            .icon(crate::sidebar_controls::icon(
                include_bytes!("../assets/settings/Settings.svg"),
                12.,
            ));
        Popover::new("compact-session-settings")
            .anchor(Anchor::BottomLeft)
            .p_1()
            .trigger(trigger)
            .on_open_change(move |open, _, cx| {
                if *open {
                    let _ = source.update(cx, |s, cx| {
                        s.controls.compact_tab = None;
                        s.load_models(true, cx);
                        cx.notify();
                    });
                }
            })
            .content(move |_, w, cx| {
                let popup = cx.weak_entity();
                let Some(workspace) = owner.upgrade() else {
                    return div();
                };
                let state = workspace.read(cx);
                if state.selector_scope() != scope {
                    return div();
                }
                let settings = state.compact_settings();
                let key = state.controls.compact_tab.as_deref();
                let Some(active) = settings
                    .iter()
                    .find(|v| Some(v.id.as_str()) == key)
                    .or(settings.first())
                else {
                    return div();
                };
                let c = Colors::get(cx);
                let rail = settings
                    .iter()
                    .fold(v_flex().w(px(144.)).gap(px(2.)).pr_1(), |rail, entry| {
                        rail.child(tab(entry, active.id == entry.id, owner.clone(), c))
                    });
                let detail = if active.id == "model" {
                    crate::model_picker::view((owner.clone(), scope.clone()), popup, w, cx)
                        .into_any_element()
                } else {
                    values(active, (owner.clone(), popup), scope.clone(), c).into_any_element()
                };
                let height = (f32::from(w.viewport_size().height) * 0.6).min(384.);
                let width = (f32::from(w.viewport_size().width) - 24.).min(352.);
                h_flex()
                    .items_start()
                    .max_h(px(height))
                    .w(px(width))
                    .child(
                        div()
                            .id("session-setting-rail")
                            .border_r_1()
                            .border_color(c.border)
                            .max_h(px(height))
                            .overflow_y_scroll()
                            .child(rail),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .max_h(px(height))
                            .overflow_hidden()
                            .pl_1()
                            .child(detail),
                    )
            })
    }
    fn compact_settings(&self) -> Vec<Setting> {
        let scope = self.selector_scope();
        let selection = self.selector_selection();
        let mut settings = self.controls.settings(&scope, &selection);
        let id = selection.values.get("model");
        let name = self
            .controls
            .catalogs
            .get(&scope.0)
            .and_then(|catalog| catalog.models.iter().find(|model| Some(&model.id) == id))
            .map(|model| model.name.clone())
            .or_else(|| id.cloned())
            .unwrap_or_else(|| "选择模型".into());
        let after_mode = usize::from(settings.first().is_some_and(|s| s.id == "mode"));
        settings.insert(
            after_mode,
            Setting {
                id: "model".into(),
                label: "模型".into(),
                current: name,
                options: vec![],
            },
        );
        settings
    }
}
fn tab(setting: &Setting, active: bool, owner: WeakEntity<Workspace>, colors: Colors) -> Button {
    let id = setting.id.clone();
    let label = setting
        .options
        .iter()
        .find(|o| o.id == setting.current)
        .map(|v| v.name.clone())
        .unwrap_or_else(|| setting.current.clone());
    Button::new(SharedString::from(format!("compact-tab:{id}")))
        .accessibility_label(setting.label.clone())
        .flex()
        .flex_col()
        .items_start()
        .w_full()
        .rounded(px(8.))
        .px_2()
        .py(px(6.))
        .gap(px(2.))
        .when(active, |b| b.bg(colors.muted))
        .child(div().text_sm().child(setting.label.clone()))
        .child(
            div()
                .text_xs()
                .truncate()
                .text_color(colors.muted_fg)
                .child(label),
        )
        .on_click(move |_, _, cx| {
            let _ = owner.update(cx, |s, cx| {
                s.controls.compact_tab = Some(id.clone());
                cx.notify();
            });
        })
}
fn values(
    setting: &Setting,
    target: (WeakEntity<Workspace>, WeakEntity<PopoverState>),
    scope: crate::selector_state::Scope,
    colors: Colors,
) -> impl IntoElement {
    let mut list = v_flex()
        .id("compact-setting-values")
        .max_h(px(364.))
        .overflow_y_scroll()
        .gap(px(2.));
    for option in &setting.options {
        let (owner, popup) = target.clone();
        let scope = scope.clone();
        let (key, value) = (setting.id.clone(), option.id.clone());
        list = list.child(
            Button::new(SharedString::from(format!("compact-value:{value}")))
                .accessibility_label(option.name.clone())
                .w_full()
                .min_h(px(32.))
                .px_2()
                .py_1()
                .rounded(px(8.))
                .when(setting.current == value, |b| {
                    b.bg(colors.primary.opacity(0.1))
                })
                .child(
                    v_flex()
                        .items_start()
                        .child(div().text_sm().child(option.name.clone()))
                        .children(
                            option
                                .description
                                .clone()
                                .map(|d| div().text_xs().text_color(colors.muted_fg).child(d)),
                        ),
                )
                .on_click(move |_, w, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        if s.selector_scope() == scope {
                            s.set_selector(key.clone(), value.clone(), cx);
                        }
                    });
                    let _ = popup.update(cx, |p, cx| p.dismiss(w, cx));
                }),
        );
    }
    list
}
