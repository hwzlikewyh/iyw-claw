use super::*;
use gpui_kit::{
    base::Button,
    component::{h_flex, tooltip::Tooltip, ActiveTheme, Icon, IconName},
    prelude::FluentBuilder,
};

const STRIP_HEIGHT: f32 = 36.;
const TAB_WIDTH: f32 = 192.;
const TAB_ICON: f32 = 14.;
const CLOSE_SIZE: f32 = 20.;

impl Browser {
    pub(super) fn tabs(&self, cx: &Context<Self>) -> Div {
        let strip = h_flex()
            .id("browser-tabs")
            .role(Role::TabList)
            .aria_label("浏览器标签页")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_x_scroll()
            .track_scroll(&self.tab_scroll)
            .children(
                self.state
                    .tabs
                    .iter()
                    .enumerate()
                    .map(|tab| self.tab_item(tab, cx)),
            );
        let hover = cx.theme().muted;
        h_flex()
            .h(px(STRIP_HEIGHT))
            .flex_shrink_0()
            .bg(hover.opacity(0.3))
            .border_b_1()
            .border_color(cx.theme().border)
            .child(strip)
            .child(
                Button::new("browser-new-tab")
                    .accessibility_label("新建浏览器标签页")
                    .tooltip(|w, cx| Tooltip::new("新建页签").build(w, cx))
                    .size(px(STRIP_HEIGHT))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(move |s| s.bg(hover))
                    .child(Icon::new(IconName::Plus).size(px(16.)))
                    .on_click(cx.listener(|s, _, _, _| s.request_tab())),
            )
    }

    fn tab_item(
        &self,
        (index, tab): (usize, &Tab),
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = tab.id.clone();
        let active = Some(&id) == self.state.active.as_ref();
        let title = if tab.title.trim().is_empty() || tab.url == "about:blank" {
            "新标签页".to_owned()
        } else {
            tab.title.clone()
        };
        let drag = DraggedTab {
            tab: id.clone(),
            title: title.clone(),
        };
        let theme = cx.theme();
        let muted = theme.muted;
        let select = self.select_button((index, id, title), active, cx);
        h_flex()
            .id(("browser-tab-group", index))
            .group("browser-tab")
            .when(self.can_move(), |v| {
                v.on_drag(drag, |payload, _, _, cx| cx.new(|_| payload.clone()))
                    .on_drop::<DraggedTab>(
                        cx.listener(move |b, tab: &DraggedTab, _, cx| {
                            b.reorder(&tab.tab, index, cx)
                        }),
                    )
            })
            .h_full()
            .w(px(TAB_WIDTH))
            .flex_shrink_0()
            .px_2()
            .gap_2()
            .text_xs()
            .border_r_1()
            .border_color(theme.border)
            .when(active, |v| {
                v.bg(theme.background).text_color(theme.foreground)
            })
            .when(!active, |v| {
                v.text_color(theme.muted_foreground)
                    .hover(move |s| s.bg(muted.opacity(0.6)))
            })
            .child(select)
            .child(self.close_button((index, tab.id.clone(), active), cx))
    }

    fn select_button(
        &self,
        (index, id, title): (usize, String, String),
        active: bool,
        cx: &Context<Self>,
    ) -> Button {
        let tooltip = title.clone();
        let loading = self.pending.contains_key(&id) || self.loading.contains(&id);
        let glyph = if loading {
            crate::running_badge::spinner(
                px(TAB_ICON), cx.theme().primary, crate::running_badge::SESSION_PERIOD,
            ).into_any_element()
        } else {
            Icon::from(gpui_kit::assets::IconName::Earth)
                .size(px(TAB_ICON))
                .flex_shrink_0()
                .into_any_element()
        };
        Button::new(("browser-tab", index))
            .role(Role::Tab)
            .selected(active)
            .accessibility_label(title.clone())
            .tooltip(move |w, cx| Tooltip::new(tooltip.clone()).build(w, cx))
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .gap_2()
            .child(glyph)
            .child(div().flex_1().min_w_0().truncate().child(title))
            .on_click(cx.listener(move |s, _, _, _| {
                if s.state.active.as_ref() != Some(&id) {
                    s.send(json!({"action":"activate","tab":id}));
                }
            }))
    }

    fn close_button(
        &self,
        (index, id, active): (usize, String, bool),
        cx: &Context<Self>,
    ) -> Button {
        let hover = cx.theme().muted;
        Button::new(("close-browser-tab", index))
            .accessibility_label("关闭浏览器标签")
            .tooltip(|w, cx| Tooltip::new("关闭页签").build(w, cx))
            .size(px(CLOSE_SIZE))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .hover(move |v| v.bg(hover))
            .when(!active, |b| {
                b.opacity(0.)
                    .group_hover("browser-tab", |s| s.opacity(1.))
                    .in_focus(|s| s.opacity(1.))
            })
            .child(Icon::new(IconName::Close).size(px(12.)))
            .on_click(cx.listener(move |s, _, _, cx| {
                if s.host.busy() || s.closing.as_ref() == Some(&id) {
                    return;
                }
                if s.state.active.as_ref() == Some(&id) && s.state.full {
                    s.closing = Some(id.clone());
                    s.surface = None;
                    s.prompt = None;
                    cx.notify();
                }
                s.send(json!({"action":"close","tab":id}));
            }))
    }
}

#[derive(Clone)]
struct DraggedTab {
    tab: String,
    title: String,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .rounded_md()
            .shadow_md()
            .px_2()
            .py_1p5()
            .text_xs()
            .max_w(px(TAB_WIDTH))
            .truncate()
            .child(self.title.clone())
    }
}
