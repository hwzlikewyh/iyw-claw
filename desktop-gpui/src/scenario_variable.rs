use crate::{
    appearance::Colors,
    scenario_content::{Skill, Variable},
};
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants},
        h_flex,
        input::{InlineTokenContext, Input, InputEvent, InputState, InputToken, TextareaState},
        menu::{DropdownMenu, PopupMenu, PopupMenuItem},
        v_flex,
    },
    *,
};

pub(crate) fn render(
    token: &InlineTokenContext,
    draft: &Entity<TextareaState>,
    w: &mut Window,
    cx: &mut App,
) -> AnyElement {
    if let Some(file) = crate::attachment::Attachment::read(token.token()) {
        return crate::attachment_badge::render(&file, token, w, cx);
    }
    if crate::composer_sources::source(token.token()).is_some() {
        return div().w(px(0.)).h(px(0.)).overflow_hidden().into_any_element();
    }
    if let Some(skill) = Skill::from_token(token.token()) {
        if skill.hidden {
            return div()
                .w(px(0.))
                .h(px(0.))
                .overflow_hidden()
                .into_any_element();
        }
        return InputToken::new(token).into_any_element();
    }
    let Some(variable) = Variable::from_token(token.token()) else {
        return InputToken::new(token).into_any_element();
    };
    let value = variable.value(token.token()).to_owned();
    let custom =
        variable.kind == "input" || variable.custom || (value == "自定义" && variable.allow_custom);
    let c = Colors::get(cx);
    let mut controls = h_flex();
    if variable.kind == "select" {
        controls = controls.child(select(&variable, &value, draft));
    }
    if custom {
        let input = field(
            &variable,
            if value == "自定义" { "" } else { &value },
            draft,
            w,
            cx,
        );
        controls = controls.child(
            Input::new(&input)
                .aria_label(format!("{}自定义值", variable.label))
                .appearance(false)
                .bordered(false)
                .w(px(128.))
                .h(px(27.5))
                .text_size(px(12.5))
                .line_height(px(13.75)),
        );
    }
    variable_frame(&variable.label, controls, c)
}

fn variable_frame(label: &str, controls: Div, c: Colors) -> AnyElement {
    v_flex()
        .mx(px(3.52))
        .my(px(3.2))
        .min_w(px(88.))
        .min_h(px(39.2))
        .rounded(px(9.6))
        .border_1()
        .border_color(c.border)
        .bg(c.background)
        .overflow_hidden()
        .child(
            div()
                .px(px(9.92))
                .pt(px(4.48))
                .pb(px(3.2))
                .border_b_1()
                .border_color(c.border.opacity(0.75))
                .bg(c.muted.opacity(0.32))
                .text_size(px(10.56))
                .line_height(px(10.56))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.muted_fg)
                .child(label.to_owned()),
        )
        .child(controls)
        .into_any_element()
}
fn field(
    variable: &Variable,
    value: &str,
    draft: &Entity<TextareaState>,
    w: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    let owner = draft.downgrade();
    let mut spec = variable.clone();
    spec.custom = true;
    let value = value.to_owned();
    let placeholder = if variable.placeholder.is_empty() {
        "填写"
    } else {
        &variable.placeholder
    }
    .to_owned();
    let input = w.use_keyed_state(
        SharedString::from(format!("scenario-field:{}", variable.instance)),
        cx,
        |w, cx| {
            cx.subscribe_in(
                &cx.entity(),
                w,
                move |field: &mut InputState, _, event: &InputEvent, w, cx| {
                    if matches!(event, InputEvent::Change) {
                        let value = field.value().to_string();
                        let (owner, spec) = (owner.clone(), spec.clone());
                        w.defer(cx, move |w, cx| update(&owner, &spec, &value, w, cx));
                    }
                },
            )
            .detach();
            InputState::new(w, cx)
                .placeholder(placeholder)
                .default_value(value.clone())
        },
    );
    if !input.read(cx).focus_handle(cx).is_focused(w) && input.read(cx).value().as_ref() != value {
        input.update(cx, |input, cx| input.set_value(value, w, cx));
    }
    input
}
fn select(variable: &Variable, value: &str, draft: &Entity<TextareaState>) -> impl IntoElement {
    let label = if variable.custom {
        "自定义"
    } else if value.is_empty() {
        "请选择"
    } else {
        value
    };
    let (spec, owner) = (variable.clone(), draft.downgrade());
    Button::new(SharedString::from(format!(
        "scenario-select:{}",
        variable.instance
    )))
    .ghost()
    .accessibility_label(variable.label.clone())
    .h(px(27.5))
    .min_w(px(88.))
    .px(px(9.92))
    .text_size(px(12.5))
    .label(label.to_owned())
    .icon(gpui_kit::component::IconName::ChevronDown)
    .dropdown_menu(move |menu, _, _| options(menu, &spec, &owner))
}
fn options(mut menu: PopupMenu, spec: &Variable, owner: &WeakEntity<TextareaState>) -> PopupMenu {
    let mut labels = vec!["请选择".to_owned()];
    labels.extend(
        spec.options
            .iter()
            .filter(|o| o.as_str() != "自定义" || spec.allow_custom)
            .cloned(),
    );
    if spec.allow_custom && !labels.iter().any(|s| s == "自定义") {
        labels.push("自定义".into());
    }
    for label in labels {
        let (owner, spec) = (owner.clone(), spec.clone());
        menu = menu.item(PopupMenuItem::new(label.clone()).on_click(move |_, w, cx| {
            let mut spec = spec.clone();
            spec.custom = label == "自定义";
            let value = if spec.custom || label == "请选择" {
                ""
            } else {
                label.as_str()
            };
            let (spec, owner, value) = (spec.clone(), owner.clone(), value.to_owned());
            w.defer(cx, move |w, cx| update(&owner, &spec, &value, w, cx));
        }));
    }
    menu.max_h(px(320.)).scrollable(true)
}
fn update(
    owner: &WeakEntity<TextareaState>,
    spec: &Variable,
    value: &str,
    w: &mut Window,
    cx: &mut App,
) {
    let Some(draft) = owner.upgrade() else { return };
    let range = draft
        .read(cx)
        .tokens()
        .iter()
        .find(|span| {
            Variable::from_token(span.token()).is_some_and(|v| v.instance == spec.instance)
        })
        .map(|span| span.range());
    let (Some(range), Ok(token)) = (range, spec.token(value)) else {
        return;
    };
    draft.update(cx, |draft, cx| {
        if let Err(error) = draft.replace_range_with_token(range, token, w, cx) {
            eprintln!("场景变量编辑未应用：{error}");
        }
    });
}
