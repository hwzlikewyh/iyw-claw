use crate::{
    appearance::Colors, selector_data::Setting, selector_state::Scope, workspace::Workspace,
};
use gpui_kit::{
    component::{Disableable, Sizable},
    component::{
        button::{Button, ButtonVariants},
        h_flex,
        menu::{DropdownMenu, PopupMenu, PopupMenuItem},
        popover::Popover,
    },
    *,
};

impl Workspace {
    pub(super) fn session_selectors(&self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let scope = self.selector_scope();
        let choice = self.selector_selection();
        let mut settings = self.controls.settings(&scope, &choice);
        let owner = cx.weak_entity();
        let mut row = h_flex().min_w_0().gap_1().flex_wrap();
        if settings.first().is_some_and(|s| s.id == "mode") {
            row = row.child(setting_button(
                settings.remove(0),
                (owner.clone(), scope.clone()),
                self.controls.saving.is_some(),
                cx,
            ));
        }
        row = row.child(self.model_selector(w, cx));
        for setting in settings
            .into_iter()
            .filter(|s| s.id == "collaboration_mode")
        {
            row = row.child(setting_button(
                setting,
                (owner.clone(), scope.clone()),
                self.controls.saving.is_some(),
                cx,
            ));
        }
        row
    }
    fn model_selector(&self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scope = self.selector_scope();
        let choice = self.selector_selection();
        let catalog = self.controls.catalogs.get(&scope.0);
        let selected = self.controls.requested_model.as_ref().or_else(||choice.values.get("model"));
        let model = catalog.and_then(|c| c.models.iter().find(|m| Some(&m.id) == selected));
        let label = model.map(|m| m.name.clone()).unwrap_or_else(|| {
            selected
                .map(|id| {
                    if catalog.is_some_and(|c| !c.loading && c.error.is_none() && c.revision > 0) {
                        format!("{id}（不可用）")
                    } else {
                        id.clone()
                    }
                })
                .unwrap_or_else(|| {
                    if catalog.is_some_and(|c| c.loading) {
                        "模型加载中…".into()
                    } else {
                        "选择模型".into()
                    }
                })
        });
        let owner = cx.weak_entity();
        let picker_owner = owner.clone();
        let c = Colors::get(cx);
        let trigger = Button::new("model-selector")
            .ghost()
            .xsmall()
            .h(px(24.))
            .rounded_full()
            .px(px(10.))
            .bg(c.primary.opacity(0.1))
            .text_size(px(12.))
            .accessibility_label(format!("模型：{label}"))
            .tooltip(if self.controls.requested_model.is_some(){format!("正在切换到 {label}")}else{"选择模型".into()})
            .disabled(self.pending || self.busy)
            .children(self.controls.requested_model.as_ref().map(|_|gpui_kit::component::spinner::Spinner::new().with_size(px(12.))))
            .child(
                model
                    .and_then(|m| m.icon.as_ref())
                    .and_then(|url| self.controls.icons.get(url))
                    .and_then(Clone::clone)
                    .map(|image| img(image).size(rems(0.875)).into_any_element())
                    .unwrap_or_else(|| {
                        gpui_kit::component::Icon::from(gpui_kit::assets::IconName::Box)
                            .size(rems(0.875))
                            .into_any_element()
                    }),
            )
            .child(div().max_w(rems(10.)).truncate().child(label))
            .child(
                gpui_kit::component::Icon::from(gpui_kit::assets::IconName::ChevronDown)
                    .size(rems(0.75))
                    .text_color(c.muted_fg),
            );
        Popover::new("model-picker")
            .overlay_closable(false)
            .anchor(Anchor::BottomLeft)
            .trigger(trigger)
            .appearance(false)
            .p_0()
            .on_open_change(move |open, _, cx| {
                if *open {
                    let _ = owner.update(cx, |s, cx| s.load_models(true, cx));
                }
            })
            .content(move |_, w, cx| {
                let popup = cx.weak_entity();
                crate::model_picker::view((picker_owner.clone(), scope.clone()), popup, w, cx)
            })
    }
}
pub(crate) fn setting_button(
    setting: Setting,
    target: (WeakEntity<Workspace>, Scope),
    disabled: bool,
    cx: &App,
) -> impl IntoElement {
    let name = setting
        .options
        .iter()
        .find(|o| o.id == setting.current)
        .map(|o| o.name.as_str())
        .unwrap_or(&setting.current)
        .to_owned();
    let c = Colors::get(cx);
    Button::new(SharedString::from(format!("selector:{}", setting.id)))
        .ghost()
        .xsmall()
        .h(px(24.))
        .rounded_full()
        .px_2()
        .text_size(px(12.))
        .text_color(c.muted_fg)
        .label(name.clone())
        .child(gpui_kit::component::Icon::from(gpui_kit::assets::IconName::ChevronDown)
            .size(rems(0.75)).text_color(c.muted_fg))
        .tooltip(setting.label.clone())
        .accessibility_label(format!("{}：{name}", setting.label))
        .disabled(disabled)
        .dropdown_menu(move |menu, _, _| options(menu, &setting, &target))
}
fn options(
    mut menu: PopupMenu,
    setting: &Setting,
    (owner, scope): &(WeakEntity<Workspace>, Scope),
) -> PopupMenu {
    for option in &setting.options {
        let description = option.description.clone();
        let name = option.name.clone();
        let (owner, scope, id, value) = (
            owner.clone(),
            scope.clone(),
            setting.id.clone(),
            option.id.clone(),
        );
        menu = menu.item(
            PopupMenuItem::element(move |_, cx| {
                let c = Colors::get(cx);
                gpui_kit::component::v_flex()
                    .id(SharedString::from(format!("option:{name}")))
                    .role(Role::MenuItem)
                    .aria_label(name.clone())
                    .gap_1()
                    .py_1()
                    .max_w(px(320.))
                    .child(div().child(name.clone()))
                    .children(description.clone().map(|description| {
                        div().text_xs().text_color(c.muted_fg).child(description)
                    }))
            })
            .checked(option.id == setting.current)
            .on_click(move |_, _, cx| {
                let _ = owner.update(cx, |s, cx| {
                    if s.selector_scope() == scope {
                        s.set_selector(id.clone(), value.clone(), cx);
                    }
                });
            }),
        );
    }
    menu.min_w(px(200.))
        .max_w(px(360.))
        .max_h(px(320.))
        .scrollable(true)
}
