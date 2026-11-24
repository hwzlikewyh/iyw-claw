use super::*;
use gpui_kit::component::{
    button::{Button as CalendarButton, ButtonVariants},
    calendar::{Calendar, CalendarEvent, CalendarState, Date},
    popover::Popover,
    Disableable, Sizable,
};

impl Question {
    pub(super) fn date_input(&self, index: usize, locked: bool, cx: &Context<Self>) -> Div {
        let field = &self.fields[index];
        let Editor::Short(input) = &field.editor else {
            return div();
        };
        let owner = cx.weak_entity();
        let key = format!("question-calendar:{}:{}", self.id, field.spec.id);
        let trigger = CalendarButton::new(("open-question-date", index))
            .ghost()
            .small()
            .size(px(28.))
            .disabled(locked)
            .icon(gpui_kit::assets::IconName::Calendar)
            .tooltip("选择日期")
            .accessibility_label(format!("选择日期：{}", field.spec.header));
        let popup = Popover::new(("question-date", index))
            .anchor(Anchor::BottomRight)
            .trigger(trigger)
            .content(move |_, w, cx| {
                let popup = cx.weak_entity();
                let owner = owner.clone();
                let calendar = w.use_keyed_state(SharedString::from(key.clone()), cx, |w, cx| {
                    let value = owner.upgrade().map(|q| q.read(cx).fields[index].value(cx));
                    let mut calendar = CalendarState::new(w, cx);
                    if let Some(day) = value.and_then(|v| v.parse().ok()) {
                        calendar.apply_date(Date::Single(Some(day)));
                    }
                    cx.subscribe_in(
                        &cx.entity(),
                        w,
                        move |_, _, event: &CalendarEvent, w, cx| {
                            let CalendarEvent::Selected(Date::Single(Some(day))) = event else {
                                return;
                            };
                            let (value, owner, popup) =
                                (day.to_string(), owner.clone(), popup.clone());
                            w.defer(cx, move |w, cx| {
                                let _ = owner.update(cx, |q, cx| {
                                    if !q.flags(cx).0 {
                                        q.fields[index].set_value(value, w, cx);
                                        cx.notify();
                                    }
                                });
                                let _ = popup.update(cx, |p, cx| p.dismiss(w, cx));
                            });
                        },
                    )
                    .detach();
                    calendar
                });
                Calendar::new(&calendar)
            });
        let c = Colors::get(cx);
        h_flex()
            .w_full()
            .min_w_0()
            .h(px(32.))
            .rounded(px(8.))
            .border_1()
            .border_color(c.border)
            .bg(c.background)
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(input)
                        .aria_label(field.spec.header.clone())
                        .appearance(false)
                        .bordered(false)
                        .disabled(locked)
                        .text_xs(),
                ),
            )
            .child(popup)
    }
}
