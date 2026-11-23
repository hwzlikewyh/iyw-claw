use super::*;
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::{base::Button, component::input::Textarea};

impl QuickMessages {
    fn heading(&self, c: Colors) -> Div {
        let icon = h_flex()
            .size(px(28.))
            .rounded(px(8.))
            .bg(c.muted)
            .justify_center()
            .child(
                super::super::navigation::glyph("MessageSquareText", 16.).text_color(c.muted_fg),
            );
        let labels = v_flex()
            .gap(px(2.))
            .child(
                div()
                    .text_base()
                    .line_height(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text("快捷消息")),
            )
            .child(
                div()
                    .text_xs()
                    .line_height(px(16.))
                    .text_color(c.muted_fg)
                    .child(text("管理可复用的消息片段。拖拽以调整顺序。")),
            );
        h_flex().gap(px(10.)).pb_4().child(icon).child(labels)
    }
    fn editor(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut panel = panel(c).when(f32::from(w.viewport_size().width) >= 1024., |v| {
            v.rounded_l_none().border_l_0()
        });
        if self.selected.is_none() {
            return panel
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(c.muted_fg)
                .child(text("选择一条快捷消息进行编辑。"));
        }
        let title = self.field(&self.title, "标题", w, cx);
        let body = Textarea::new(&self.body)
            .aria_label("内容")
            .h(px(260.))
            .rounded(px(14.))
            .px(px(2.))
            .py(px(2.))
            .bg(c.field())
            .border_color(c.border)
            .text_sm();
        let fields = v_flex()
            .p_4()
            .gap_4()
            .child(field_label("标题", title))
            .child(field_label("内容", body));
        let actions = h_flex()
            .justify_between()
            .border_t_1()
            .border_color(c.border)
            .px_4()
            .py_3()
            .child(
                action("quick-delete", "删除", false, c)
                    .text_color(c.danger())
                    .disabled(self.pending.is_some())
                    .child(quick_icon("Trash2", 14.))
                    .child(text("删除"))
                    .on_click(cx.listener(|s, _, w, cx| s.confirm_delete(w, cx))),
            )
            .child(
                action("quick-save", "保存", true, c)
                    .disabled(self.pending.is_some() || !self.is_dirty(cx))
                    .child(quick_icon("Save", 14.))
                    .child(text("保存"))
                    .on_click(cx.listener(|s, _, w, cx| s.save(w, cx))),
            );
        panel = panel.child(
            div()
                .id("quick-fields")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(fields),
        );
        panel.child(actions)
    }
    pub(super) fn field(
        &self,
        input: &Entity<InputState>,
        label: &'static str,
        w: &Window,
        cx: &App,
    ) -> impl IntoElement {
        let c = Colors::get(cx);
        let focused = input.read(cx).focus_handle(cx).is_focused(w);
        Styled::h(
            Input::new(input)
                .aria_label(label)
                .focus_bordered(false)
                .rounded_full()
                .px_3()
                .text_sm()
                .bg(c.field())
                .border_color(if focused { c.primary } else { c.border })
                .when(focused, |f| {
                    f.shadow(vec![BoxShadow::new(px(0.), px(0.), c.primary.opacity(0.5))
                        .spread_radius(px(3.))])
                }),
            px(36.),
        )
    }
    fn confirm_delete(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.rows.iter().find(|m| Some(m.id) == self.selected) else {
            return;
        };
        let id = item.id;
        let name = item.label().to_owned();
        let owner = cx.weak_entity();
        self.delete_error = None;
        let focus_cancel = cx.focus_handle();
        let opening_focus = focus_cancel.clone();
        w.open_alert_dialog(cx, move |alert, window, cx| {
            let colors = Colors::get(cx);
            let pending = owner
                .upgrade()
                .is_some_and(|s| s.read(cx).pending == Some(Operation::Delete));
            let failure = owner
                .upgrade()
                .and_then(|s| s.read(cx).delete_error.clone());
            let footer = Self::delete_footer(
                (owner.clone(), id),
                (focus_cancel.clone(), focus_cancel.is_focused(window)),
                pending,
                colors,
            );
            let body = v_flex()
                .px_6()
                .pt_6()
                .pb_4()
                .gap_6()
                .child(
                    v_flex()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_size(px(18.))
                                .line_height(px(28.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(text("删除快捷消息？")),
                        )
                        .child(
                            div()
                                .text_sm()
                                .line_height(px(20.))
                                .text_color(colors.muted_fg)
                                .child(text(format!("将永久删除“{name}”。确定吗？"))),
                        ),
                )
                .when_some(failure, |v, msg| {
                    v.child(div().text_xs().text_color(colors.danger()).child(text(msg)))
                });
            alert
                .centered()
                .entrance(gpui_kit::component::dialog::DialogEntrance::Fade)
                .w(px(448f32.min(
                    (f32::from(window.viewport_size().width) - 32.).max(1.),
                )))
                .rounded(px(26.))
                .p_0()
                .border_0()
                .close_button(false)
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, _, _| !pending)
                .child(body)
                .footer(footer.px_6().pb_6())
        });
        w.on_next_frame(move |w, cx| w.focus(&opening_focus, cx));
    }
    fn delete_footer(
        (owner, id): (WeakEntity<Self>, i32),
        (focus, focused): (FocusHandle, bool),
        pending: bool,
        colors: Colors,
    ) -> Div {
        let cancel = action("quick-delete-cancel", "取消", false, colors)
            .track_focus(&focus)
            .tab_index(0)
            .when(focused, |b| {
                b.border_color(colors.primary).shadow(vec![BoxShadow::new(
                    px(0.),
                    px(0.),
                    colors.primary.opacity(0.5),
                )
                .spread_radius(px(3.))])
            })
            .h(px(36.))
            .disabled(pending)
            .child(text("取消"))
            .on_click(|_, w, cx| w.close_dialog(cx));
        let confirm = action("quick-delete-confirm", "删除", true, colors)
            .tab_index(1)
            .h(px(36.))
            .disabled(pending)
            .child(text("删除"))
            .on_click(move |_, w, cx| {
                let _ = owner.update(cx, |s, cx| s.remove(id, w, cx));
            });
        h_flex().justify_end().gap_2().child(cancel).child(confirm)
    }
}
pub(super) fn panel(c: Colors) -> Div {
    v_flex()
        .size_full()
        .min_w_0()
        .min_h_0()
        .rounded(px(10.))
        .border_1()
        .border_color(c.border)
        .bg(c.panel)
        .overflow_hidden()
}
fn field_label(label: &'static str, input: impl IntoElement) -> Div {
    v_flex()
        .gap(px(6.))
        .child(
            div()
                .text_xs()
                .line_height(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .child(text(label)),
        )
        .child(input)
}
pub(super) fn action(id: &'static str, label: &'static str, primary: bool, c: Colors) -> Button {
    Button::new(id)
        .accessibility_label(label)
        .h(px(32.))
        .px(px(12.))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .gap(px(6.))
        .text_sm()
        .rounded_full()
        .font_weight(FontWeight::MEDIUM)
        .when(primary, |b| b.bg(c.primary).text_color(white()))
        .when(!primary, |b| {
            b.bg(c.field()).border_1().border_color(c.border)
        })
        .styles(|s| s.disabled(|b| b.opacity(0.5)))
}
pub(super) fn quick_icon(name: &str, size: f32) -> gpui_kit::component::Icon {
    let source: &[u8] = match name {
        "Trash2" => include_bytes!("../assets/dialog/Trash2.svg"),
        "Save" => include_bytes!("../assets/settings/Save.svg"),
        "GripVertical" => include_bytes!("../assets/settings/GripVertical.svg"),
        _ => include_bytes!("../assets/settings/Plus.svg"),
    };
    crate::sidebar_controls::icon(source, size)
}
impl Render for QuickMessages {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        if self.pending == Some(Operation::Load) && self.rows.is_empty() {
            return h_flex()
                .size_full()
                .justify_center()
                .gap_2()
                .text_sm()
                .text_color(c.muted_fg)
                .child(gpui_kit::component::spinner::Spinner::new())
                .child(text("加载快捷消息…"));
        }
        let window = f32::from(w.viewport_size().width);
        let width = (window - if window >= 768. { 208. } else { 0. } - 40.).max(1.);
        let min = 280f32.min(width * 0.55);
        let max = (width - 420.).max(min);
        let left = (width * 0.34).clamp(min, max);
        let body = h_resizable("quick-message-panels")
            .child(
                resizable_panel()
                    .size(px(left))
                    .size_range(px(min)..px(max))
                    .child(self.list_panel(w, cx)),
            )
            .child(
                resizable_panel()
                    .size_range(px((width - max - 1.).max(1.))..px(width))
                    .child(self.editor(w, cx)),
            );
        v_flex()
            .size_full()
            .p_5()
            .child(self.heading(c))
            .when_some(self.error.clone(), |v, e| {
                v.child(
                    h_flex()
                        .gap_2()
                        .mb_3()
                        .p_2()
                        .text_xs()
                        .text_color(c.danger())
                        .child(text(e))
                        .child(
                            action("quick-retry", "重试", false, c)
                                .child(text("重试"))
                                .on_click(cx.listener(|s, _, w, cx| s.reload(w, cx))),
                        ),
                )
            })
            .child(div().flex_1().min_h_0().min_w_0().child(body))
    }
}
