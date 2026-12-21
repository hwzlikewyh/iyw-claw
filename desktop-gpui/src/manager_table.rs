use super::*;
use gpui_kit::{
    base::Button,
    component::{checkbox::Checkbox, Disableable, Sizable},
    prelude::FluentBuilder,
};

const MIN_TABLE: f32 = 672.;
const ROW_HEIGHT: f32 = 42.;
fn col(fraction: f32) -> Div {
    div()
        .flex_basis(px(0.))
        .flex_grow(fraction)
        .min_w_0()
        .px(px(8.))
        .truncate()
}
fn check_cell() -> Div {
    h_flex().w(px(40.)).flex_shrink_0().px(px(12.))
}
impl Manager {
    fn table_heading(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let count = self.targets().len();
        let all = count > 0 && count == self.rows.len();
        let checkbox = Checkbox::new("manager-select-all")
            .accessibility_label("全选")
            .small()
            .checked(all)
            .indeterminate(count > 0 && !all)
            .disabled(self.locked() || self.rows.is_empty())
            .on_change(cx.listener(|s, all, _, cx| {
                s.selected.clear();
                if *all {
                    s.selected.extend(s.rows.iter().map(|r| r.chat.id));
                }
                cx.notify();
            }));
        let mut head = h_flex()
            .w_full()
            .h(px(33.))
            .bg(c.muted)
            .text_color(c.muted_fg)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .child(check_cell().child(checkbox));
        for (label, width) in ["会话名称", "项目", "智能体", "状态", "更新"]
            .iter()
            .zip(self.widths)
        {
            head = head.child(col(width).child(text(*label)));
        }
        head.child(col(self.widths[5]))
    }
    fn locked(&self) -> bool {
        self.pending || self.query.is_some()
    }
    pub(super) fn table(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut body = v_flex()
            .min_w(px(MIN_TABLE))
            .w_full()
            .h_full()
            .child(self.table_heading(cx));
        if self.rows.is_empty() {
            let filtered = !self.input.read(cx).value().trim().is_empty()
                || self.project.is_some()
                || self.agent.is_some()
                || self.status.is_some();
            let message = if self.query.is_some() {
                "加载中…"
            } else if filtered {
                "没有匹配的会话"
            } else {
                "暂无会话"
            };
            if self.error.is_none() {
                body = body.child(
                    div()
                        .p(px(40.))
                        .text_center()
                        .text_sm()
                        .text_color(c.muted_fg)
                        .child(text(message)),
                );
            }
        } else {
            let owner = cx.weak_entity();
            body = body.child(
                uniform_list("manager-rows", self.rows.len(), move |range, _, cx| {
                    owner
                        .update(cx, |s, cx| {
                            range
                                .filter_map(|i| s.rows.get(i).map(|r| s.row(r, cx)))
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default()
                })
                .track_scroll(&self.scroll)
                .flex_1()
                .min_h_0()
                .w_full(),
            );
        }
        div()
            .min_h_0()
            .min_w_0()
            .flex_1()
            .rounded(px(8.))
            .border_1()
            .border_color(c.border)
            .overflow_hidden()
            .child(
                div()
                    .id("manager-horizontal")
                    .size_full()
                    .overflow_x_scroll()
                    .child(body),
            )
    }
    fn row(&self, row: &Row, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let id = row.chat.id;
        let title = row.title().to_owned();
        let selected = self.selected.contains(&id);
        let checkbox = Checkbox::new(("manager-select", id as usize))
            .accessibility_label(format!("选择会话: {title}"))
            .small()
            .checked(selected)
            .disabled(self.locked())
            .on_change(cx.listener(move |s, checked, _, cx| {
                if *checked {
                    s.selected.insert(id);
                } else {
                    s.selected.remove(&id);
                }
                cx.notify();
            }));
        let item = row.clone();
        let name = Button::new(("manager-title", id as usize))
            .accessibility_label(title.clone())
            .tooltip({
                let hint = title.clone();
                move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx)
            })
            .focus_visible(move |v| v.text_color(c.primary_text()).underline())
            .disabled(self.pending)
            .w_full()
            .overflow_hidden()
            .flex()
            .justify_start()
            .items_center()
            .text_left()
            .hover(move |b| b.text_color(c.primary))
            .child(div().truncate().child(text(title)))
            .on_click(cx.listener(move |s, _, w, cx| s.open_row(item.clone(), w, cx)));
        let folder = self.folder_name(row);
        let (status, color) = labels::STATES
            .iter()
            .find(|(key, _, _)| *key == row.chat.status)
            .map(|(_, v, r)| (*v, *r))
            .unwrap_or((&row.chat.status, 0x9ca3af));
        let state = h_flex()
            .gap(px(6.))
            .child(
                div()
                    .flex_shrink_0()
                    .size(px(6.))
                    .rounded_full()
                    .bg(rgb(color)),
            )
            .child(text(status.to_owned()));
        h_flex()
            .w_full()
            .h(px(ROW_HEIGHT))
            .border_t_1()
            .border_color(c.border)
            .text_xs()
            .when(selected, |v| v.bg(c.primary.opacity(0.05)))
            .hover(move |v| v.bg(c.muted.opacity(0.4)))
            .child(check_cell().child(checkbox))
            .child(col(self.widths[0]).child(name))
            .child(
                col(self.widths[1])
                    .text_color(c.muted_fg)
                    .child(text(folder)),
            )
            .child(col(self.widths[2]).child(self.agent_cell(&row.chat.agent_type)))
            .child(col(self.widths[3]).child(state))
            .child(
                col(self.widths[4])
                    .text_color(c.muted_fg)
                    .child(crate::relative_time::relative_time(&row.chat.updated_at)),
            )
            .child(self.pin_cell(row, cx))
    }
    fn agent_cell(&self, key: &str) -> Div {
        let name = self.agent_name(key);
        let icon = crate::agent_glyph::image(key)
            .map(|i| img(i).size(px(14.)).into_any_element())
            .unwrap_or_else(|| {
                h_flex()
                    .size(px(14.))
                    .justify_center()
                    .rounded_full()
                    .text_size(px(9.))
                    .bg(rgb(0x64748b))
                    .text_color(white())
                    .child(name.chars().next().unwrap_or('?').to_string())
                    .into_any_element()
            });
        h_flex()
            .gap(px(6.))
            .child(icon)
            .child(text(name.to_owned()))
    }
    fn pin_cell(&self, row: &Row, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let id = row.chat.id;
        let pinned = row.chat.pinned_at.is_some();
        let label = if pinned { "取消置顶" } else { "置顶" };
        let pin = Button::new(("manager-pin", id as usize))
            .accessibility_label(label)
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(label).build(w, cx))
            .aria_toggled(pinned.into())
            .focus_visible(move |v| v.bg(c.muted).text_color(c.primary_text()))
            .active(move |v| v.bg(c.primary.opacity(0.12)))
            .disabled(self.locked())
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .hover(move |b| b.bg(c.muted))
            .when(pinned, |b| b.text_color(c.primary))
            .child(crate::sidebar_controls::icon(
                if pinned {
                    include_bytes!("../assets/dialog/PinOff.svg")
                } else {
                    include_bytes!("../assets/dialog/Pin.svg")
                },
                12.,
            ))
            .on_click(
                cx.listener(move |s, _, w, cx| s.run(batch::Action::Pin(!pinned), vec![id], w, cx)),
            );
        col(self.widths[5]).child(pin)
    }
}
