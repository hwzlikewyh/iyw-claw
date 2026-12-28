use super::{routes::*, *};
use gpui_kit::component::{Icon, IconName};
use std::sync::Arc;

const EDIT_URL: &str = "https://ai.iyw.cn/#/route-groups";

pub(super) fn dot(status: Health, c: Colors) -> Div {
    let color = match status {
        Health::Ok => rgb(0x10b981).into(),
        Health::Warn => rgb(0xf59e0b).into(),
        Health::Bad => rgb(0xef4444).into(),
        Health::Off => c.muted_fg.opacity(0.4),
    };
    div().size(px(6.)).rounded_full().flex_shrink_0().bg(color)
}

fn group_price(group: &Group, selected: bool, c: Colors) -> Div {
    h_flex().w(rems(5.)).flex_shrink_0().justify_end().gap_1()
        .text_size(px(11.)).text_color(c.muted_fg)
        .child(dot(group.health, c))
        .when_some(group.range, |v, (low, high)| {
            v.when(low != high, |v| v.child("~")).child(price_label(low, selected, c))
        })
}

pub(super) fn status_badge(health: Health, c: Colors) -> Div {
    h_flex().flex_shrink_0().gap_1().rounded_full().bg(c.muted).px_2().py(px(2.))
        .text_size(px(11.)).text_color(c.muted_fg).child(dot(health, c)).child(health.label())
}

fn heading(group: &Group, c: Colors) -> Div {
    h_flex().gap_2().justify_between()
        .child(div().min_w_0().text_base().font_weight(FontWeight::SEMIBOLD).child(group.name.clone()))
        .child(status_badge(group.health, c))
}

fn fields(group: &Group, c: Colors) -> Div {
    let field = |key, value: String| {
        h_flex().justify_between().gap_2().py(px(6.)).text_size(px(13.))
            .child(div().text_color(c.muted_fg).child(key))
            .child(div().min_w_0().text_right().font_weight(FontWeight::MEDIUM).child(value))
    };
    v_flex()
        .child(field("路由方式", group.routing.clone()))
        .when_some(group.range, |v, (low, high)| {
            if low == high {
                v.child(field("消耗倍率", multiplier(low)).text_color(amber(c)))
            } else {
                v.child(v_flex().gap_1().py(px(6.)).text_size(px(13.))
                    .child(div().text_color(c.muted_fg).child("消耗倍率（按实际用到的渠道）"))
                    .child(div().text_right().text_color(amber(c)).font_weight(FontWeight::MEDIUM)
                        .child(format!("{} ~ {}", multiplier(low), multiplier(high)))))
            }
        })
        .when(group.rule_count > 0, |v| v.child(field("条件规则", format!("{} 条", group.rule_count))))
        .when_some(group.affinity.clone(), |v, value| v.child(field("会话粘性", value)))
}

impl ModelPicker {
    pub(super) fn group_row(
        &self,
        group: &Arc<Group>,
        (index, active, compact): (usize, bool, bool),
        cx: &Context<Self>,
    ) -> Button {
        let c = Colors::get(cx);
        let owner = self.owner.upgrade();
        let state = owner.as_ref().map(|o| &o.read(cx).controls);
        let selected = !self.revision.failed && state.is_some_and(|s| s.routes.choice.group.as_ref() == Some(&group.id));
        let saving = state.is_none_or(|s| s.saving.is_some() || s.routes.saving);
        let badge = h_flex().size_4().flex_shrink_0().justify_center().rounded(px(4.))
            .bg(amber(c).opacity(0.14)).text_color(amber(c)).text_size(px(10.))
            .font_weight(FontWeight::BOLD).child("组");
        let hover = group.id.clone();
        let pick = group.clone();
        let items = self.items.clone();
        let hint = format!("{} · {}", group.name, group.health.label());
        Button::new(("route-group", index))
            .role(Role::ListBoxOption)
            .tab_stop(false)
            .accessibility_label(group.name.clone())
            .selected(selected).disabled(saving)
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
            .flex().items_center().w_full().min_w_0().h(rems(row_height(compact)))
            .gap_2().rounded(px(8.)).px_2().text_sm()
            .when(active, |s| s.bg(c.muted))
            .when(selected, |s| s.bg(c.primary.opacity(0.1)))
            .focus_visible(move |s| s.bg(c.primary.opacity(0.14)))
            .child(badge)
            .child(div().min_w_0().flex_1().truncate()
                .when(selected, |v| v.font_weight(FontWeight::SEMIBOLD)).child(group.name.clone()))
            .child(group_price(group, selected, c))
            .child(check_mark(selected, c))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_hover(cx.listener(move |s, over, w, cx| {
                if *over && !w.last_input_was_keyboard() {
                    s.show(Key::Group(hover.clone()), None, cx);
                }
            }))
            .on_click(cx.listener(move |s, _, w, cx| {
                if Rc::ptr_eq(&items, &s.items) { s.select_group(&pick, w, cx); }
            }))
    }

    pub(super) fn group_summary(&self, cx: &App) -> Option<Div> {
        let owner = self.owner.upgrade()?;
        let workspace = owner.read(cx);
        let controls = &workspace.controls;
        let id = match &self.preview {
            Some(Key::Group(id)) => id,
            Some(Key::Model(_)) => return None,
            None => controls.routes.choice.group.as_ref()?,
        };
        let group = controls.catalogs.get(&self.scope.0)?.routes.group(id)?;
        let selection = self.selection(workspace);
        let uncovered = selection.values.get("model").filter(|model| !model.is_empty() && !group.models.contains(model));
        let c = Colors::get(cx);
        let note = group.note.as_deref().unwrap_or("我的路由组").to_owned();
        Some(behavior::surface(c).rounded(px(16.)).w(rems(15.)).p_4().gap_2()
            .child(heading(group, c))
            .child(div().text_xs().line_height(px(20.)).text_color(c.muted_fg).child(note))
            .child(fields(group, c))
            .when_some(uncovered, |v, model| {
                v.child(div().rounded(px(8.)).px_2().py(px(6.)).text_xs().line_height(px(20.))
                    .border_1().border_color(amber(c).opacity(0.25)).bg(amber(c).opacity(0.08)).text_color(amber(c))
                    .child(format!("当前模型「{model}」不在这个路由组里，请求仍走后端默认路由。路由组只对组内模型生效。")))
            })
            .child(div().h(px(1.)).bg(c.primary.opacity(0.1)))
            .child(edit_group(c)))
    }
}

pub(super) fn edit_link(c: Colors) -> Button {
    Button::new("manage-route-groups")
        .accessibility_label("去编辑路由组")
        .flex().w_full().items_center().justify_start().flex_shrink_0().gap_1p5()
        .border_t_1().border_color(c.primary.opacity(0.1))
        .px_3().py_2().text_size(px(12.5)).text_color(c.primary_text())
        .hover(move |s| s.bg(c.muted)).focus_visible(move |s| s.bg(c.muted))
        .child(Icon::new(IconName::ExternalLink).size(rems(0.875)))
        .child("去编辑路由组")
        .on_click(|_, _, cx| cx.open_url(EDIT_URL))
}

fn edit_group(c: Colors) -> Div {
    // 按 Tab 时 Kit 按按钮边界滚动。命中区跟随说明行高度，窄窗换行后也能看完整。
    let edit = Button::new("edit-route-groups")
        .accessibility_label("去编辑")
        .flex().items_center().self_stretch()
        .flex_shrink_0()
        .rounded(px(6.))
        .py(px(6.))
        .group("route-edit")
        .focus_visible(move |s| s.bg(c.primary.opacity(0.12)).text_color(c.primary_text()))
        .child(div().rounded(px(6.)).border_1().border_color(c.border)
            .px_2().py_1().font_weight(FontWeight::MEDIUM)
            .group_hover("route-edit", move |s| s.bg(c.muted)).child("去编辑"))
        .on_click(|_, _, cx| cx.open_url(EDIT_URL));
    h_flex()
        .justify_between()
        .gap_2()
        .rounded(px(8.))
        .bg(c.primary.opacity(0.05))
        .px_2()
        .text_xs()
        .child(div().min_w_0().py(px(6.)).text_color(c.muted_fg).child("想修改组成员或路由规则？"))
        .child(edit)
}
