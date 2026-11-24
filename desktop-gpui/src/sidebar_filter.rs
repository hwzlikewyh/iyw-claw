use crate::{dialog_controls::text, sidebar_controls as controls, workspace::Workspace};
use gpui_kit::base::Button;
use gpui_kit::component::{
    button::{Button as StyledButton, ButtonVariants},
    popover::Popover,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

impl Workspace {
    pub(super) fn sidebar_filter(&self, cx: &Context<Self>) -> Popover {
        let colors = crate::appearance::Colors::get(cx);
        let owner = cx.weak_entity();
        let visibility = owner.clone();
        Popover::new("sidebar-filter")
            .anchor(Anchor::TopRight)
            .trigger(
                StyledButton::new("sidebar-filter-trigger")
                    .ghost()
                    .size(px(28.))
                    .rounded(px(8.))
                    .accessibility_label("筛选会话")
                    .icon(controls::icon(
                        include_bytes!("../assets/sidebar/ListFilter.svg"),
                        14.,
                    )),
            )
            .on_open_change(move |open, _, cx| {
                let _ = visibility.update(cx, |s, cx| {
                    s.show_web_layers(!open && s.dialog_count == 0, cx)
                });
            })
            .content(move |_, _, cx| {
                let active = owner
                    .upgrade()
                    .and_then(|s| s.read(cx).home.status_filter.clone());
                let mut body = v_flex()
                    .w(px(304.))
                    .gap_1()
                    .font(crate::dialog_controls::font())
                    .child(
                        div()
                            .px_2()
                            .pb_2()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(text("筛选会话")),
                    );
                for (key, label) in [
                    (None, "全部"),
                    (Some("in_progress"), "进行中"),
                    (Some("pending_review"), "待复查"),
                    (Some("completed"), "已完成"),
                    (Some("cancelled"), "已取消"),
                ] {
                    let selected = active.as_deref() == key;
                    let owner = owner.clone();
                    body = body.child(
                        Button::new(label)
                            .accessibility_label(label)
                            .flex()
                            .items_center()
                            .h(px(32.))
                            .px_2()
                            .rounded(px(4.))
                            .text_size(px(12.))
                            .child(text(label))
                            .when(selected, |s| s.bg(colors.muted))
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |s, cx| {
                                    s.home.status_filter = key.map(str::to_owned);
                                    s.rebuild_tree();
                                    cx.notify();
                                });
                            }),
                    );
                }
                body
            })
    }
}
