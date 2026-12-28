use crate::{
    appearance::Colors,
    composer_dropdown::{accent, radio, secondary, Menu},
    selector_data::{OptionItem, Setting},
    selector_state::Scope,
    workspace::Workspace,
};
use gpui_kit::{
    assets::IconName,
    prelude::FluentBuilder,
    component::{
        button::{Button, ButtonVariants},
        h_flex, popover::Popover, v_flex, ActiveTheme, Disableable, Icon, Sizable,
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
            row = row.child(session_setting(
                settings.remove(0),
                (owner.clone(), scope.clone()),
                (self.controls.saving.is_some(), cx),
            ));
        }
        row = row.child(self.model_selector(w, cx));
        for setting in settings
            .into_iter()
            .filter(|s| s.id == "collaboration_mode")
        {
            row = row.child(session_setting(
                setting,
                (owner.clone(), scope.clone()),
                (self.controls.saving.is_some(), cx),
            ));
        }
        row
    }
    fn model_selector(&self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.member_model_selector((self.selector_scope(), None),cx)
    }
    fn model_trigger(&self, (scope, member): (&Scope, Option<crate::model_picker::Member>), cx: &Context<Self>) -> Button {
        let choice = self.picker_selection(member, scope);
        let catalog = self.controls.catalogs.get(&scope.0);
        let requested = self.controls.requested_model.as_ref().filter(|_| member.is_none());
        let failed = self.controls.failed_model.as_ref().filter(|_| member.is_none());
        let selected = requested.or_else(|| choice.values.get("model"));
        let model = catalog.and_then(|c| c.models.iter().find(|m| Some(&m.id) == selected));
        let group = self.controls.group_name(&scope.0).filter(|_| requested.is_none() && failed.is_none());
        let current = model.map(|m| m.name.clone()).unwrap_or_else(|| missing_model(catalog, selected));
        let hint = if requested.is_some() {
            format!("正在切换到 {current}")
        } else if let Some(id) = failed {
            let target = catalog.and_then(|c| c.models.iter().find(|m| &m.id == id));
            format!("切换到 {} 失败，当前模型为 {current}，请重新选择", target.map_or(id, |m| &m.name))
        } else if let Some(group) = &group {
            if selected.is_some_and(|id| self.controls.group_covers(&scope.0, id)) {
                format!("路由组 {group} · 请求模型 {current}")
            } else {
                format!("路由组 {group} 未覆盖 {current}，请求使用默认路由")
            }
        } else {
            format!("选择模型 · {current}")
        };
        let label = group.unwrap_or(current);
        let c = Colors::get(cx);
        Button::new("model-selector")
            .ghost()
            .xsmall()
            .h(px(24.))
            .rounded_full()
            .px(px(10.))
            .bg(c.primary.opacity(0.1))
            .text_size(px(12.))
            .accessibility_label(format!("模型：{label}"))
            .tooltip(hint)
            .disabled(self.pending || self.busy || self.delivery.dispatching(self.tab_id()))
            .children(requested.map(|_|gpui_kit::component::spinner::Spinner::new().with_size(px(12.))))
            .child(self.selector_icon(model))
            .child(div().max_w(rems(10.)).truncate().child(label))
            .child(
                gpui_kit::component::Icon::from(gpui_kit::assets::IconName::ChevronDown)
                    .size(rems(0.75))
                    .text_color(c.muted_fg),
            )
    }

    fn selector_icon(&self, model: Option<&crate::selector_data::Model>) -> AnyElement {
        let image = model.and_then(|m| m.icon.as_ref())
            .and_then(|url| self.controls.icons.get(url)).and_then(Clone::clone);
        match image {
            Some(image) => img(image).size(rems(0.875)).into_any_element(),
            None => Icon::from(IconName::Box).size(rems(0.875)).into_any_element(),
        }
    }

    pub(crate) fn member_model_selector(&self, (scope, member): (Scope, Option<crate::model_picker::Member>), cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let picker_owner = owner.clone();
        let trigger = self.model_trigger((&scope, member), cx);
        let agent = scope.0.clone();
        Popover::new("model-picker")
            .overlay_closable(false)
            .anchor(Anchor::BottomLeft)
            .trigger(trigger)
            .appearance(false)
            .p_0()
            .on_open_change(move |open, _, cx| {
                if *open {
                    let _ = owner.update(cx, |s, cx| {
                        s.refresh_routes(cx);
                        s.load_agent_models((agent.clone(),true), cx);
                    });
                }
            })
            .content(move |_, w, cx| {
                let popup = cx.weak_entity();
                crate::model_picker::member_view((picker_owner.clone(), scope.clone(),member), popup, w, cx)
            })
    }
}

fn missing_model(catalog: Option<&crate::selector_state::Catalog>, selected: Option<&String>) -> String {
    match selected {
        Some(id) if catalog.is_some_and(|c| !c.loading && c.error.is_none() && c.revision > 0) => {
            format!("{id}（不可用）")
        }
        Some(id) => id.clone(),
        None if catalog.is_some_and(|c| c.loading) => "模型加载中…".into(),
        None => "选择模型".into(),
    }
}

fn session_setting(
    setting: Setting,
    (owner, scope): (WeakEntity<Workspace>, Scope),
    (disabled, cx): (bool, &App),
) -> impl IntoElement {
    setting_button(setting, (disabled, cx), move |id, value, cx| {
        let _ = owner.update(cx, |s, cx| {
            if s.selector_scope() == scope {
                s.set_selector(id.to_owned(), value.to_owned(), cx);
            }
        });
    })
}

pub(crate) fn setting_button(
    setting: Setting,
    (disabled, cx): (bool, &App),
    select: impl Fn(&str, &str, &mut App) + 'static,
) -> impl IntoElement {
    let name = setting
        .options
        .iter()
        .find(|o| o.id == setting.current)
        .map(|option| option.name.as_str())
        .unwrap_or_else(|| if setting.current.is_empty() { &setting.label } else { &setting.current });
    let muted = cx.theme().muted_foreground;
    let trigger = Button::new(SharedString::from(format!("selector:{}", setting.id)))
        .custom(crate::composer_dropdown::trigger_style(cx))
        .xsmall()
        .h_6()
        .rounded_full()
        .px_1()
        .gap(rems(0.125))
        .text_xs()
        .text_color(muted)
        .accessibility_label(format!("{}：{name}", setting.label))
        .tooltip(setting.label.clone())
        .disabled(disabled || setting.options.is_empty())
        .child(div().max_w(rems(10.)).truncate().child(name.to_owned()))
        .child(Icon::from(IconName::ChevronDown).size_3().text_color(muted));
    let select = std::rc::Rc::new(select);
    Popover::new(SharedString::from(format!("choices:{}", setting.id)))
        .anchor(Anchor::BottomLeft)
        .appearance(false)
        .trigger(trigger)
        .content(move |_, w, cx| {
            let mut menu = Menu::default();
            for choice in &setting.options {
                let (key, value) = (setting.id.clone(), choice.id.clone());
                let select = select.clone();
                let checked = value == setting.current;
                let row = menu.row(choice.name.clone(), cx, move |_, cx| {
                    if !checked {
                        select(&key, &value, cx);
                    }
                });
                menu.push(option_row(row, (choice, checked, &setting.id), cx), w, cx);
            }
            menu.render((setting.label.clone(), 20., 0.6), w, cx)
        })
}

fn option_row(
    row: gpui_kit::base::Button,
    (option, checked, kind): (&OptionItem, bool, &str),
    cx: &App,
) -> gpui_kit::base::Button {
    let muted = secondary(cx);
    let description = option.description.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let text = option_text(&option.name, description, cx);
    let row = row
        .when_some(description, |r, note| r.aria_description(note.to_owned()))
        .child(Icon::from(choice_icon(kind, &option.id)).size_4()
            .flex_shrink_0().text_color(if checked { accent(cx) } else { muted }))
        .child(text);
    radio(row, checked, cx)
}

fn option_text(name: &str, description: Option<&str>, cx: &App) -> Div {
    let muted = secondary(cx);
    let note = description.unwrap_or_default();
    let (detail, caution) = note.strip_suffix('】').and_then(|s| s.rsplit_once('【'))
        .map_or((note, None), |(body, warning)| (body, Some(warning)));
    let title = h_flex()
        .min_w_0()
        .gap_2()
        .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(name.to_owned()))
        .when_some(caution, |v, warning| {
            let ink = cx.theme().warning.blend(cx.theme().popover_foreground.opacity(0.55));
            v.child(div().flex_shrink_0().text_xs().text_color(ink).child(warning.to_owned()))
        });
    v_flex()
        .flex_1()
        .min_w_0()
        .gap(rems(0.125))
        .child(title)
        .when(!detail.is_empty(), |v| {
            v.child(div().text_xs().line_height(rems(1.0625)).text_color(muted).child(detail.to_owned()))
        })
}

fn choice_icon(kind: &str, id: &str) -> IconName {
    match id {
        "default" if kind == "collaboration_mode" => IconName::Workflow,
        "read-only" => IconName::Eye,
        "plan" => IconName::ClipboardList,
        "agent" => IconName::Bot,
        "agent-full-access" | "bypassPermissions" | "yolo" => IconName::ShieldAlert,
        "auto_edit" | "acceptEdits" => IconName::PencilLine,
        "build" | "act" => IconName::Play,
        "auto" => IconName::Zap,
        "dontAsk" => IconName::ShieldOff,
        _ => IconName::ShieldCheck,
    }
}
