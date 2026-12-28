use super::{content::web_url, label, NativeDialog, Notice, Panel};
use crate::{
    appearance::Colors,
    dialog_controls::{font, Metrics},
};
use gpui_kit::{
    base::Button,
    component::{h_flex, text::TextView, v_flex, Icon, IconName},
    prelude::FluentBuilder,
    *,
};

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = Metrics::new(self.scale.get(), cx);
        let max = (w.viewport_size().height - m.dp(32.)).max(m.dp(1.));
        let area = match &self.alert {
            Some((item, count)) => self.alert_body((item, *count), w, cx),
            None => m.surface(label("title"), None, cx).child(self.list(cx)),
        };
        area.id("announcements").max_h(max).overflow_y_scroll()
    }
}

impl Panel {
    fn alert_body(&self, (item, count): (&Notice, usize), w: &Window, cx: &Context<Self>) -> Div {
        let m = Metrics::new(self.scale.get(), cx);
        let c = Colors::get(cx);
        let narrow = w.viewport_size().width < px(640.);
        let content = body(item, 0, c)
            .id("announcement-content")
            .max_h(m.dp(288.))
            .overflow_y_scroll();
        let footer = m
            .footer(w)
            .child(
                m.button("announcement-dismiss", label("dismissToday"), false)
                    .on_click(cx.listener(|s, _, w, cx| s.close(true, w, cx))),
            )
            .child(
                m.button("announcement-read", label("gotIt"), true)
                    .on_click(cx.listener(|s, _, w, cx| s.close(false, w, cx))),
            );
        v_flex()
            .p(m.dp(24.))
            .gap(m.dp(24.))
            .font(font())
            .min_w_0()
            .when(narrow, |v| v.max_w(m.dp(320.)).mx_auto())
            .child(header(item, (narrow, &m), c))
            .child(content)
            .child(footer)
            .when(count > 1, |v| {
                let counter = label("counter")
                    .replace("{current}", "1")
                    .replace("{total}", &count.to_string());
                v.child(
                    div()
                        .text_center()
                        .text_xs()
                        .text_color(c.muted_fg)
                        .child(counter),
                )
            })
    }

    fn close(&mut self, dismiss: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(modal) = &self.modal {
            self.dismiss_today = dismiss;
            NativeDialog::dismiss(modal, w, cx);
        }
    }

    fn list(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let result = match &self.items {
            None => return status("loading", c),
            Some(Ok(items)) if items.is_empty() => return status("empty", c),
            Some(Ok(items)) => items,
            Some(Err(_)) => {
                let m = Metrics::new(self.scale.get(), cx);
                return h_flex()
                    .gap_2()
                    .justify_between()
                    .child(
                        div()
                            .id("announcement-error")
                            .role(Role::Alert)
                            .child(label("loadFailed")),
                    )
                    .child(
                        m.button("announcement-retry", label("retry"), false)
                            .on_click(cx.listener(|s, _, _, cx| s.reload(cx))),
                    );
            }
        };
        v_flex().w_full().min_w_0().children(
            result
                .iter()
                .enumerate()
                .map(|(index, item)| self.row((index, item), c, cx)),
        )
    }

    fn row(&self, (index, item): (usize, &Notice), c: Colors, cx: &Context<Self>) -> Div {
        let expanded = self.expanded.contains(&index);
        let arrow = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let button = Button::new(("announcement", index))
            .accessibility_label(item.title.clone())
            .w_full()
            .min_w_0()
            .flex()
            .items_start()
            .gap_1()
            .py_1()
            .rounded(px(4.))
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .hover(move |s| s.bg(c.muted))
            .focus_visible(move |s| s.bg(c.muted).text_color(c.primary))
            .child(Icon::new(arrow).mt(px(3.)).size(px(14.)).flex_shrink_0())
            .child(div().min_w_0().flex_1().child(item.title.clone()))
            .on_click(cx.listener(move |s, _, _, cx| s.toggle(index, cx)));
        v_flex()
            .w_full()
            .min_w_0()
            .py_2()
            .gap_2()
            .when(index > 0, |v| v.border_t_1().border_color(c.border))
            .child(button)
            .when(expanded && !item.summary.is_empty(), |v| {
                v.child(div().text_sm().child(item.summary.clone()))
            })
            .when(expanded, |v| v.child(body(item, index, c)))
    }

    fn toggle(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(Ok(items)) = &self.items else { return };
        let Some(item) = items.get(index) else { return };
        if !self.expanded.remove(&index) {
            self.expanded.insert(index);
            self.viewed.insert(item.id.clone());
        }
        cx.notify();
    }
}

fn status(key: &str, c: Colors) -> Div {
    div().text_sm().text_color(c.muted_fg).child(
        div()
            .id("announcement-status")
            .role(Role::Status)
            .child(label(key)),
    )
}

fn header(item: &Notice, (narrow, m): (bool, &Metrics), c: Colors) -> Div {
    let (icon, color) = match item.level.as_str() {
        "error" => (IconName::TriangleAlert, c.danger()),
        "warning" => (
            IconName::TriangleAlert,
            rgb(if c.dark { 0xfbbf24 } else { 0xd97706 }).into(),
        ),
        _ => (IconName::Info, c.foreground),
    };
    let media = h_flex()
        .justify_center()
        .flex_shrink_0()
        .rounded_full()
        .bg(c.muted)
        .size(m.dp(64.))
        .text_color(color)
        .child(Icon::new(icon).size(m.dp(32.)));
    let description = v_flex()
        .min_w_0()
        .gap(m.dp(6.))
        .when(narrow, |v| v.text_center())
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_size(m.dp(18.))
                .child(item.title.clone()),
        )
        .when(!item.summary.is_empty(), |v| {
            v.child(
                div()
                    .text_color(c.muted_fg)
                    .text_sm()
                    .child(item.summary.clone()),
            )
        });
    let row = if narrow {
        v_flex().items_center().gap(m.dp(14.))
    } else {
        h_flex().items_start().gap(m.dp(24.))
    };
    row.min_w_0().child(media).child(description)
}

fn body(item: &Notice, index: usize, c: Colors) -> Div {
    let area = div()
        .w_full()
        .min_w_0()
        .text_sm()
        .line_height(rems(1.5))
        .text_color(c.muted_fg);
    if item.html {
        area.child(
            TextView::html(("announcement-html", index), item.body.clone())
                .selectable(true)
                .on_link_click(|uri, _, _, cx| {
                    if web_url(uri.as_str()) {
                        cx.open_url(uri.as_str());
                    }
                }),
        )
    } else {
        area.child(item.body.clone())
    }
}
