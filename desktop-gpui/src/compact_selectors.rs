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
                        s.refresh_routes(cx);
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
                let height = (w.viewport_size().height * 0.6).min(px(384.));
                let width = (w.viewport_size().width - px(36.)).min(w.rem_size() * 25.);
                let rail_width = (width * 0.36).min(px(144.));
                let rail = settings
                    .iter()
                    .fold(v_flex().w(rail_width).gap(px(2.)).pr_1(), |rail, entry| {
                        rail.child(tab(entry, active.id == entry.id, owner.clone(), c))
                    });
                let detail = if active.id == "model" {
                    crate::model_picker::view((owner.clone(), scope.clone()), popup, w, cx)
                        .into_any_element()
                } else {
                    let key = SharedString::from(format!("compact-options:{}", active.id));
                    let scroll = w.use_keyed_state(key, cx, |_, _| {
                        let scroll = ScrollHandle::new();
                        if let Some(ix) = active.options.iter().position(|o| o.id == active.current) {
                            scroll.scroll_to_item(ix);
                        }
                        scroll
                    });
                    let scroll = scroll.read(cx).clone();
                    let list = values(active, (owner.clone(), popup), scope.clone(), c)
                        .max_h(height).track_scroll(&scroll);
                    div().relative().child(list)
                        .child(gpui_kit::base::Scrollbar::vertical(&scroll)
                            .mode(gpui_kit::base::ScrollbarMode::Hover))
                        .into_any_element()
                };
                h_flex()
                    .items_start()
                    .max_h(height)
                    .w(width)
                    .child(
                        div()
                            .id("session-setting-rail").role(Role::Group).aria_label("智能体设置")
                            .flex_shrink_0().w(rail_width)
                            .border_r_1()
                            .border_color(c.border)
                            .max_h(height)
                            .overflow_y_scroll()
                            .child(rail),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .max_h(height)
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
                current: self.controls.group_name(&scope.0)
                    .filter(|_| self.controls.failed_model.is_none()).unwrap_or(name),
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
    let hint = format!("{} · {label}", setting.label);
    Button::new(SharedString::from(format!("compact-tab:{id}")))
        .accessibility_label(setting.label.clone())
        .selected(active)
        .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
        .hover(move |v| v.bg(colors.muted))
        .focus_visible(move |v| v.bg(colors.primary.opacity(0.12)))
        .flex()
        .flex_col()
        .items_start()
        .w_full()
        .rounded(px(8.))
        .px_2()
        .py(px(6.))
        .gap(px(2.))
        .when(active, |b| b.bg(colors.muted))
        .child(div().w_full().truncate().text_sm().line_height(rems(1.25))
            .font_weight(FontWeight::MEDIUM).child(setting.label.clone()))
        .child(
            div()
                .w_full().text_xs().line_height(rems(1.))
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
) -> Stateful<Div> {
    let mut list = v_flex()
        .id("compact-setting-values")
        .role(Role::Group).aria_label(setting.label.clone())
        .overflow_y_scroll()
        .gap(px(2.));
    for option in &setting.options {
        let (owner, popup) = target.clone();
        let scope = scope.clone();
        let (key, value) = (setting.id.clone(), option.id.clone());
        let chosen = setting.current == value;
        list = list.child(
            Button::new(SharedString::from(format!("compact-value:{value}")))
                .accessibility_label(option.name.clone())
                .selected(chosen)
                .flex().items_start().justify_start().gap_1p5().w_full().min_w_0()
                .min_h(rems(2.25)).flex_shrink_0()
                .px_2().py_2().rounded(px(8.))
                .hover(move |v| v.bg(colors.muted))
                .focus_visible(move |v| v.bg(colors.primary.opacity(0.14)))
                .when(chosen, |b| b.bg(colors.primary.opacity(0.09)))
                .child(
                    v_flex().min_w_0().flex_1().gap_0p5()
                        .items_start()
                        .child(div().text_sm().line_height(rems(1.25)).child(option.name.clone()))
                        .children(
                            option
                                .description
                                .clone()
                                .map(|d| div().w_full().text_xs().line_height(rems(1.125)).text_color(colors.muted_fg).child(d)),
                        ),
                )
                .child(div().size_4().mt_0p5().flex_shrink_0().when(chosen, |v| {
                    v.child(gpui_kit::component::Icon::from(gpui_kit::assets::IconName::Check)
                        .size_4().text_color(colors.primary_text()))
                }))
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
