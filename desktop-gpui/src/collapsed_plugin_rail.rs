use super::*;
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, tooltip::Tooltip};

#[derive(Clone, Deserialize, PartialEq)]
pub(super) struct RailTab {
    id: String,
    slug: String,
    label: String,
    moving: bool,
}

impl Workspace {
    pub(crate) fn collapsed_plugin_rail(
        &self,
        w: &Window,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement> {
        let surface = self.auxiliary.as_ref()?.read(cx);
        if self.auxiliary_open
            || self.dialog_count > 0
            || surface.rail_tabs.is_empty()
            || !surface.matches(self)
        {
            return None;
        }
        let right = if w.viewport_size().width >= px(1024.) {
            rems(2.)
        } else {
            rems(0.5)
        };
        Some(
            v_flex()
                .id("collapsed-plugin-rail")
                .absolute()
                .right(right)
                .top(rems(6.))
                .max_h((w.viewport_size().height - rems(9.).to_pixels(w.rem_size())).max(px(32.)))
                .overflow_y_scroll()
                .items_end()
                .gap_2()
                .children(
                    surface
                        .rail_tabs
                        .iter()
                        .map(|tab| self.plugin_rail_button(tab, cx)),
                ),
        )
    }

    fn plugin_rail_button(&self, tab: &RailTab, cx: &Context<Self>) -> impl IntoElement {
        let id = tab.id.clone();
        let name = crate::plugin_presentation::label(Some(&tab.slug), &tab.label, cx);
        let label = format!("打开 {name}");
        let colors = Colors::get(cx);
        let icon = crate::plugin_presentation::icon(Some(&tab.slug), IconName::Boxes, px(24.), cx);
        Button::new(SharedString::from(format!("restore-plugin-{id}")))
            .group("restore-plugin")
            .accessibility_label(label.clone())
            .rounded_l_full()
            .bg(colors.muted.opacity(0.85))
            .border_1()
            .border_color(colors.border)
            .shadow_md()
            .hover(move |s| s.bg(colors.muted))
            .focus_visible(move |s| s.border_color(colors.primary))
            .child(
                h_flex()
                    .child(
                        div()
                            .hidden()
                            .group_hover("restore-plugin", |s| s.flex())
                            .pl_3()
                            .pr_1()
                            .text_sm()
                            .child(label.clone()),
                    )
                    .child(
                        div()
                            .size(rems(2.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon),
                    ),
            )
            .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
            .when(!tab.moving, |b| {
                b.cursor_pointer()
                    .on_click(cx.listener(move |s, _, w, cx| s.restore_plugin_tab(&id, w, cx)))
            })
            .when(tab.moving, |b| b.opacity(0.5))
    }

    fn restore_plugin_tab(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(surface) = self.auxiliary.clone() else {
            return;
        };
        if !surface.read(cx).matches(self)
            || !surface
                .read(cx)
                .rail_tabs
                .iter()
                .any(|t| t.id == id && !t.moving)
        {
            return;
        }
        if let Some(browser) = self.browser.as_ref().filter(|b| b.read(cx).opened()) {
            browser.update(cx, |b, cx| b.set_open(false, w, cx));
        }
        self.auxiliary_open = true;
        surface.update(cx, |s, cx| {
            s.set_open(true, cx);
            if let Some(web) = &s.web {
                let id = serde_json::json!(id);
                if let Err(e) = web.read(cx).raw().evaluate_script(&format!(
                    "window.dispatchEvent(new CustomEvent('gpui-restore-plugin',{{detail:{id}}}))"
                )) {
                    eprintln!("恢复插件标签失败：{e}");
                }
            }
        });
        cx.notify();
    }
}
