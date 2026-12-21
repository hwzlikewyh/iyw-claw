use crate::{
    appearance::Colors,
    choice_menu::ChoiceMenu,
    scenario_content::{Skill, Variable},
};
use gpui_kit::{
    prelude::FluentBuilder,
    component::{
        button::{Button, ButtonVariants},
        h_flex,
        input::{InlineTokenContext, Input, InputEvent, InputState, InputToken, TextareaState},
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
    let mut controls = h_flex().min_w_0();
    if variable.kind == "select" {
        controls = controls.child(select(&variable, &value, draft))
            .when(custom, |v| v.child(div().w(px(1.)).h(rems(1.72)).bg(c.border)));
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
                .w(rems(8.))
                .h(rems(1.72))
                .text_size(rems(0.78))
                .line_height(rems(0.858)),
        );
    }
    variable_frame(&variable.label, controls, c)
}

fn variable_frame(label: &str, controls: Div, c: Colors) -> AnyElement {
    v_flex()
        .mx(rems(0.22))
        .my(rems(0.2))
        .min_w(rems(5.5))
        .min_h(rems(2.45))
        .rounded(rems(0.6))
        .border_1()
        .border_color(c.border)
        .bg(c.background)
        .shadow(vec![BoxShadow::new(px(0.), px(1.), c.foreground.opacity(0.05)).blur_radius(px(1.))])
        .in_focus(move |v| v.border_color(c.border.blend(c.primary.opacity(0.72)))
            .bg(c.background.blend(c.primary.opacity(0.04)))
            .shadow(vec![BoxShadow::new(px(0.), px(0.), c.primary.opacity(0.18)).spread_radius(px(2.))]))
        .overflow_hidden()
        .child(
            div()
                .px(rems(0.62))
                .pt(rems(0.28))
                .pb(rems(0.2))
                .border_b_1()
                .border_color(c.border.opacity(0.75))
                .bg(c.muted.opacity(0.32))
                .text_size(rems(0.66))
                .line_height(rems(0.66))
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
    let label = if variable.custom || (value == "自定义" && variable.allow_custom) {
        "自定义"
    } else if value.is_empty() {
        "请选择"
    } else {
        value
    };
    let selected = label.to_owned();
    let (spec, owner) = (variable.clone(), draft.downgrade());
    Button::new(SharedString::from(format!(
        "scenario-select:{}",
        variable.instance
    )))
    .ghost()
    .accessibility_label(variable.label.clone())
    .h(rems(1.72))
    .min_w(rems(5.5))
    .px(rems(0.62))
    .text_size(rems(0.78))
    .max_w(rems(12.))
    .rounded_none()
    .label(selected.clone())
    .dropdown_caret(true)
    .choices(variable.label.clone(), move |menu| {
        for label in options(&spec) {
            let (owner, spec) = (owner.clone(), spec.clone());
            menu.option(label.clone(), selected == label, move |w, cx| {
                let mut spec = spec.clone();
                spec.custom = label == "自定义";
                let value = if spec.custom || label == "请选择" { String::new() } else { label.clone() };
                let owner = owner.clone();
                w.defer(cx, move |w, cx| update(&owner, &spec, &value, w, cx));
            });
        }
    })
}
fn options(spec: &Variable) -> Vec<String> {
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
    labels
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
