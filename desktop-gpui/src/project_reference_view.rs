use super::*;
use crate::dialog_controls::Metrics;
use gpui_kit::component::{tooltip::Tooltip, ActiveTheme};

pub(super) fn icon(name: IconName, size: Pixels) -> Icon {
    Icon::from(name).size(size).flex_shrink_0()
}
pub(super) fn line(id: impl Into<ElementId>, name: &str, c: Colors) -> Button {
    Button::new(id)
        .accessibility_label(name.to_owned())
        .flex()
        .w_full()
        .min_w_0()
        .items_center()
        .justify_start()
        .rounded(px(8.))
        .text_sm()
        .text_color(c.foreground)
        .hover(move |s| s.bg(c.muted.opacity(0.5)))
        .focus_visible(move |s| s.border_1().border_color(c.primary))
}
impl Picker {
    fn tabs(&self, cx: &Context<Self>) -> AnyElement {
        let c = Colors::get(cx);
        let mut row = h_flex()
            .w_full()
            .h(px(36.))
            .p(px(3.))
            .rounded(px(8.))
            .bg(c.muted);
        for (index, (label, glyph)) in [
            ("工作区", IconName::Folder),
            ("成果", IconName::PackageOpen),
        ]
        .into_iter()
        .enumerate()
        {
            row = row.child(self.tab((index, label, glyph), cx));
        }
        div()
            .id("reference-tabs")
            .role(Role::TabList)
            .aria_label("引用类型")
            .child(row)
            .into_any_element()
    }
    fn tab(
        &self,
        (index, label, glyph): (usize, &'static str, IconName),
        cx: &Context<Self>,
    ) -> Div {
        let c = Colors::get(cx);
        let artifacts = index == 1;
        let disabled = !artifacts && self.project.is_none();
        let active = self.artifacts_tab == artifacts;
        let focus = self.tab_focus[index].clone();
        let button = Button::new(("reference-tab", index))
            .accessibility_label(label)
            .track_focus(&focus)
            .tab_stop(active)
            .disabled(disabled)
            .flex()
            .flex_1()
            .h_full()
            .role(Role::Tab)
            .aria_selected(active)
            .rounded(px(6.))
            .gap(px(6.))
            .items_center()
            .justify_center()
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .when(active, |s| s.bg(c.background))
            .when(!active, |s| s.text_color(c.muted_fg))
            .when(disabled, |s| s.opacity(0.5))
            .child(icon(glyph, px(16.)))
            .child(label)
            .on_click(cx.listener(move |s, _, w, cx| s.change_tab(artifacts, w, cx)));
        div()
            .flex_1()
            .h_full()
            .flex()
            .on_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
                let target = match e.keystroke.key.as_str() {
                    "left" | "right" => !artifacts,
                    "home" => false,
                    "end" => true,
                    _ => return,
                };
                s.change_tab(target, w, cx);
                cx.stop_propagation();
            }))
            .child(button)
    }
    fn footer(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let label = self
            .selection
            .as_ref()
            .map(|s| s.label.clone())
            .unwrap_or_else(|| "选择文件或成果后添加引用".into());
        let buttons = self.footer_actions(cx);
        let layout = if f32::from(w.viewport_size().width) >= 640. {
            h_flex().justify_between()
        } else {
            v_flex().flex_col_reverse()
        };
        let summary = div()
            .id("reference-selection-path")
            .aria_label(label.to_owned())
            .flex()
            .min_w_0()
            .flex_1()
            .h(px(24.))
            .items_center()
            .text_xs()
            .text_color(c.muted_fg)
            .child(div().min_w_0().truncate().child(label.to_owned()))
            .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx));
        layout.items_center().gap_2().child(summary).child(buttons)
    }
}
impl Render for Picker {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let metrics = Metrics::new(self.scale.get(), cx);
        let browse = line("reference-browse", "选择文件夹…", c)
            .track_focus(&self.browse_focus)
            .border_1()
            .rounded_full()
            .gap(metrics.dp(6.))
            .px(metrics.dp(12.))
            .h(metrics.dp(36.))
            .font_weight(FontWeight::MEDIUM)
            .child(icon(IconName::FolderOpen, metrics.dp(16.)))
            .child("选择文件夹…")
            .when(self.selection.is_none(), |s| {
                s.bg(c.primary)
                    .border_color(c.primary)
                    .text_color(cx.theme().primary_foreground)
                    .hover(move |s| s.bg(c.primary.opacity(0.8)))
            })
            .when(self.selection.is_some(), |s| {
                s.bg(cx.theme().input.opacity(0.3)).border_color(c.border)
            })
            .on_click(cx.listener(|s, _, w, cx| s.browse(w, cx)));
        let header = v_flex()
            .gap(metrics.dp(6.))
            .pr(metrics.dp(40.))
            .child(
                div()
                    .text_size(metrics.dp(18.))
                    .line_height(metrics.dp(28.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(TITLE),
            )
            .child(
                div()
                    .text_size(metrics.dp(14.))
                    .line_height(metrics.dp(20.))
                    .text_color(c.muted_fg)
                    .child("选择文件夹，或直接引用当前工作区与成果。"),
            );
        let content = if self.artifacts_tab {
            self.artifact_panel(cx)
        } else {
            self.workspace(cx)
        };
        v_flex()
            .id("reference-form")
            .relative()
            .w_full()
            .min_w_0()
            .max_h(w.viewport_size().height - px(32.))
            .overflow_y_scroll()
            .p(metrics.dp(20.))
            .gap(metrics.dp(16.))
            .text_color(c.foreground)
            .child(header)
            .child(browse)
            .child(
                v_flex()
                    .w_full()
                    .gap_2()
                    .child(self.tabs(cx))
                    .child(content),
            )
            .child(self.footer(w, cx))
            .child(metrics.close())
    }
}
