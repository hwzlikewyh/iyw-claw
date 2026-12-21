use crate::appearance::Colors;
use gpui_kit::{
    assets::IconName,
    component::{h_flex, v_flex, Icon},
    *,
};
use gpui_kit::component::button::Button;
pub(super) fn select(id:impl Into<ElementId>,label:impl Into<SharedString>,cx:&App)->Button {
    let label = label.into();
    Button::new(id).outline().h_9().px_3().rounded_full().text_sm().line_height(rems(1.25))
        .accessibility_label(label.clone()).max_w_full()
        .child(h_flex().w_full().min_w_0().justify_between().gap_2()
            .child(div().min_w_0().truncate().child(label))
            .child(Icon::from(IconName::ChevronDown).size_4().flex_shrink_0().text_color(Colors::get(cx).muted_fg)))
}

pub(super) fn page(
    id: &'static str,
    heading: (&str, &str, IconName),
    body: Div,
    cx: &App,
) -> AnyElement {
    page_with_action(id, heading, None, body, cx)
}

pub(super) fn page_with_action(
    id: &'static str,
    heading: (&str, &str, IconName),
    action: Option<AnyElement>,
    body: Div,
    cx: &App,
) -> AnyElement {
    let c = Colors::get(cx);
    div()
        .id(id)
        .size_full()
        .overflow_y_scroll()
        .child(
            v_flex()
                .min_w_0()
                .w_full()
                .p_5()
                .gap_5()
                .child(
                    h_flex()
                        .flex_wrap()
                        .items_start()
                        .justify_between()
                        .gap_3()
                        .pb_1()
                        .child(
                            v_flex()
                                .min_w_0()
                                .gap_1p5()
                                .child(
                                    h_flex()
                                        .gap_2p5()
                                        .child(
                                            h_flex()
                                                .size_7()
                                                .flex_shrink_0()
                                                .justify_center()
                                                .rounded_md()
                                                .bg(c.muted)
                                                .child(
                                                    Icon::from(heading.2)
                                                        .size_4()
                                                        .text_color(c.muted_fg),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .line_height(rems(1.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(heading.0.to_owned()),
                                        ),
                                )
                                .children((!heading.1.is_empty()).then(|| {
                                    div()
                                        .text_sm()
                                        .line_height(rems(1.421875))
                                        .text_color(c.muted_fg)
                                        .child(heading.1.to_owned())
                                })),
                        )
                        .children(action.map(|action| div().flex_shrink_0().child(action))),
                )
                .child(body),
        )
        .into_any_element()
}

pub(super) fn section(title: &str, description: &str, body: impl IntoElement, cx: &App) -> Div {
    section_icon((title, description, None), body, cx)
}

pub(super) fn section_icon(
    heading: (&str, &str, Option<IconName>),
    body: impl IntoElement,
    cx: &App,
) -> Div {
    let (title, description, icon) = heading;
    let c = Colors::get(cx);
    v_flex()
        .w_full()
        .min_w_0()
        .rounded(rems(0.875))
        .border_1()
        .border_color(c.border)
        .bg(c.panel)
        .overflow_hidden()
        .child(
            v_flex()
                .px_4()
                .py_3()
                .border_b_1()
                .border_color(c.border)
                .child(
                    h_flex()
                        .gap_2()
                        .children(icon.map(|icon| Icon::from(icon).size_4().text_color(c.muted_fg)))
                        .child(
                            div()
                                .text_sm()
                                .line_height(rems(1.25))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title.to_owned()),
                        ),
                )
                .children((!description.is_empty()).then(|| {
                    div()
                        .mt_1()
                        .text_xs()
                        .line_height(rems(1.25))
                        .text_color(c.muted_fg)
                        .child(description.to_owned())
                })),
        )
        .child(body)
}

pub(super) fn row(title: &str, hint: &str, control: impl IntoElement, cx: &App) -> Div {
    let c = Colors::get(cx);
    h_flex()
        .w_full()
        .min_w_0()
        .gap_4()
        .px_4()
        .py_3()
        .items_center()
        .justify_between()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .line_height(rems(1.25))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.to_owned()),
                )
                .children((!hint.is_empty()).then(|| {
                    div()
                        .text_xs()
                        .line_height(rems(1.25))
                        .text_color(c.muted_fg)
                        .child(hint.to_owned())
                })),
        )
        .child(div().flex_shrink_0().child(control))
}

pub(super) fn status(message: &str, error: bool, cx: &App) -> Div {
    let c = Colors::get(cx);
    div()
        .text_sm()
        .line_height(rems(1.25))
        .text_color(if error {
            rgb(0xdc2626).into()
        } else {
            c.muted_fg
        })
        .child(message.to_owned())
}
