use super::*;
use gpui_kit::component::{button::Button, Disableable, Sizable};
use gpui_kit::prelude::FluentBuilder;
impl Render for Manager {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.update_widths(w);
        let c = Colors::get(cx);
        let height = (f32::from(w.viewport_size().height) - 32.).clamp(1., 768.);
        let pad = if f32::from(w.viewport_size().width) >= 640. {
            24.
        } else {
            16.
        };
        let mut content = v_flex()
            .relative()
            .h(px(height))
            .p(px(pad))
            .gap(px(16.))
            .font(crate::dialog_controls::font())
            .child(
                div()
                    .pr_10().min_w_0().truncate()
                    .text_size(px(18.))
                    .line_height(px(28.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(self.scope.as_ref().map_or_else(
                        || "会话管理器".to_owned(),
                        |p| format!("会话管理 — {}", p.name),
                    ))),
            )
            .child(self.filters(w, cx))
            .child(self.toolbar(cx));
        let error = self
            .error
            .as_deref()
            .or(self.catalog_error.as_deref())
            .or(self.incomplete.then_some("部分会话尚未加载，请重试。"));
        if let Some(msg) = error {
            content = content.child(
                h_flex()
                    .gap_2()
                    .text_xs()
                    .text_color(c.danger())
                    .child(div().flex_1().child(text(msg.to_owned())))
                    .child(
                        Button::new("retry-manager")
                            .outline()
                            .small().h_8().rounded_full()
                            .label("重试")
                            .disabled(self.pending || self.query.is_some())
                            .on_click(cx.listener(|s, _, _, cx| s.refresh(cx))),
                    ),
            );
        }
        if let Some(msg) = &self.notice {
            content = content.child(div().text_xs().child(text(msg.clone())));
        }
        let footer = h_flex()
            .justify_between()
            .child(
                div()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(text(format!("匹配 {} 条", self.rows.len()))),
            )
            .when(self.cursor.is_some(), |v| {
                v.child(
                    Button::new("manager-more")
                        .outline()
                        .small()
                        .h(px(36.))
                        .rounded(px(26.))
                        .px(px(12.))
                        .bg(c.field())
                        .border_color(c.border)
                        .label("加载更多")
                        .accessibility_label("加载更多")
                        .disabled(self.pending || self.query.is_some())
                        .on_click(cx.listener(|s, _, _, cx| s.load(true, cx))),
                )
            });
        content
            .child(self.table(cx))
            .child(footer)
            .child(Metrics::new(1., cx).close())
    }
}
