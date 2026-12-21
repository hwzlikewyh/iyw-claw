use crate::{appearance::Colors, title_popover::Panel, workspace::Workspace};
use gpui_kit::{
    assets::IconName,
    base::{Button, ElementExt},
    component::{h_flex, tooltip::Tooltip, Icon},
    prelude::FluentBuilder,
    *,
};
impl Workspace {
    pub(crate) fn chrome_status(&self, compact: bool, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let anchor = self.title_popover.network.clone();
        let latency = match &self.network.latency {
            Some(Ok(ms)) => format!("{ms} ms"),
            Some(Err(_)) => "测速失败".into(),
            None => "采样中…".into(),
        };
        let ms = self
            .network
            .latency
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .copied();
        let hint = format!("网络状态 · {latency}，查看测速结果");
        let glyph = if ms.is_some_and(|v| v >= 200) { IconName::TriangleAlert } else { IconName::Wifi };
        let button = Button::new("network-status")
            .occlude()
            .accessibility_label("网络状态")
            .on_prepaint(move |bounds, _, _| anchor.set(bounds))
            .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
            .flex()
            .h(px(24.))
            .items_center()
            .gap_1()
            .rounded(px(4.))
            .px_1()
            .text_size(px(11.))
            .text_color(c.primary_text())
            .hover(move |s| s.bg(c.primary.opacity(0.10)))
            .focus_visible(move |v| v.bg(c.primary.opacity(0.13)))
            .when(compact, |b| b.w(px(26.)).justify_center().child(Icon::from(glyph).size(px(14.))))
            .when(!compact && ms.is_some_and(|v| v >= 200), |b| {
                b.child(
                    Icon::from(IconName::TriangleAlert)
                        .size(px(12.))
                        .text_color(if ms.is_some_and(|v| v >= 500) {
                            c.danger()
                        } else if c.dark {
                            rgb(0xfbbf24).into()
                        } else {
                            rgb(0xb45309).into()
                        }),
                )
            })
            .when(matches!(self.network.latency, Some(Err(_))), |b| {
                b.text_color(c.danger())
            })
            .when(!compact, |b| b.child(latency))
            .on_click(cx.listener(|s, _, w, cx| s.toggle_title_popover(Panel::Network, w, cx)));
        h_flex()
            .flex_shrink_0()
            .gap(px(if compact { 4. } else { 8. }))
            .when(self.home.account.profile.logged_in, |r| {
                r.child(self.workspace_switch(compact, cx))
            })
            .child(button)
    }
}
