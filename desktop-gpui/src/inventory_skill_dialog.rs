use super::*;
use super::actions::Change;
use gpui_kit::component::switch::Switch;

impl Market {
    pub(super) fn open_local_skill(&mut self, key: (String, String), w: &mut Window, cx: &mut Context<Self>) {
        let Some(inv) = &mut self.inventory else { return };
        let Some(owner) = self.owner.upgrade() else { return };
        if owner.read(cx).dialog_count != 0 { return; }
        inv.selected = Some(key);
        let page = cx.weak_entity();
        let guard = page.clone();
        let observer = cx.entity();
        let modal = owner.update(cx, |s, cx| s.open_native_dialog((
            DialogLayout::SkillInventory, "技能详情",
            Rc::new(move |w, cx| page.update(cx, |m, cx| m.skill_details(w, cx).into_any_element())
                .unwrap_or_else(|_| div().into_any_element())),
            Rc::new(move |cx| guard.upgrade().is_none_or(|m| !m.read(cx).inventory_busy())),
        ), w, cx));
        modal.update(cx, |_, cx| cx.observe(&observer, |_, _, cx| cx.notify()).detach());
        inv.modal = Some(modal.downgrade());
        cx.notify();
    }

    fn skill_details(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let Some(inv) = &self.inventory else { return div() };
        let height = (w.viewport_size().height - px(32.)).min(w.rem_size() * 52.);
        let body = v_flex().id("inventory-detail-scroll").size_full().min_h_0().overflow_y_scroll().p_5()
            .when_some(inv.error.as_ref(), |v, message| v.child(
                div().pr_10().pb_3().text_sm().text_color(c.danger()).child(message.clone())));
        let body = if let Some(skill) = inv.selected_skill() {
            body.child(self.skill_summary(skill, cx))
                .child(self.agent_matrix(inv, skill, cx))
                .child(self.locations(inv, skill, cx))
        } else { body.child("未找到该技能，请刷新。") };
        div().relative().w_full().h(height).min_h_0().rounded(px(10.)).overflow_hidden()
            .child(body)
            .child(Button::new("close-local-skill").absolute().right_4().top_4()
                .ghost().size_8().rounded_full().tooltip("关闭").accessibility_label("关闭技能详情")
                .icon(crate::sidebar_controls::icon(include_bytes!("../assets/dialog/X.svg"), 16.))
                .disabled(inv.busy)
                .on_click(cx.listener(|s, _, w, cx| {
                    if let Some(dialog) = s.inventory.as_ref().and_then(|v| v.modal.as_ref()) {
                        NativeDialog::dismiss(dialog, w, cx);
                    }
                })))
    }

    fn skill_summary(&self, skill: &Skill, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        v_flex().min_w_0().flex_shrink_0().text_color(c.muted_fg)
            .child(h_flex().items_start().gap_2().pr_10()
                .child(div().flex_1().min_w_0().text_base().text_color(c.foreground)
                    .font_weight(FontWeight::SEMIBOLD).child(skill.name.clone()))
                .when(skill.status == "out_of_sync", |v| v.child(
                    Button::new("repair-inventory").outline().size_8().rounded_full()
                        .icon(IconName::RefreshCw).accessibility_label("修复托管投影").tooltip("修复托管投影")
                        .disabled(self.refreshing()).on_click(cx.listener(|s, _, _, cx| s.change_skill(Change::Repair, cx))))))
            .child(div().mt_1().text_size(px(11.)).font_family(cx.theme().mono_font_family.clone())
                .child(skill.skill_id.clone()))
            .child(div().mt_3().text_sm().line_height(rems(1.5)).child(skill.description().to_owned()))
            .when(!skill.dependencies.is_empty(), |v| v.child(div().mt_2().text_xs()
                .child(format!("依赖：{}", skill.dependencies.join(", ")))))
            .when(!skill.plugin_available, |v| v.child(div().mt_2().text_xs().text_color(c.danger())
                .child("所属插件当前不可用。")))
    }

    fn agent_matrix(&self, inv: &Inventory, skill: &Skill, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let blocked = skill.conflict || skill.duplicate || skill.observations.iter().all(|o| o.read_only);
        let mut rows = v_flex().mt_2().border_b_1().border_color(c.border);
        for (index, agent) in inv.agents.iter().enumerate() {
            let name = crate::session_manager::builtin_name(&agent.agent_type).unwrap_or(&agent.name).to_owned();
            let state = skill.agent_states.iter().find(|v| v.agent_type == agent.agent_type);
            let required = state.is_some_and(|v| !v.required_by.is_empty());
            let key = agent.agent_type.clone();
            let toggle = Switch::new(("inventory-agent", index)).accessibility_label(name.clone())
                .checked(state.is_some_and(|v| v.effective_enabled))
                .disabled(blocked || required || self.refreshing())
                .on_click(cx.listener(move |s, on, _, cx| s.change_skill(Change::Toggle(key.clone(), *on), cx)));
            rows = rows.child(h_flex().min_h_11().gap_3().border_t_1().border_color(c.border)
                .child(div().truncate().child(name))
                .when(required, |v| v.child(div().text_size(px(10.)).text_color(c.muted_fg).child("依赖强制启用")))
                .child(div().ml_auto().child(toggle)));
        }
        if inv.agents.is_empty() {
            rows = rows.child(div().py_3().text_color(c.muted_fg).child("没有已安装且启用的 Agent"));
        }
        section("Agent 启用状态", cx).child(rows)
    }

    fn locations(&self, inv: &Inventory, skill: &Skill, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut view = section("实际安装位置", cx).mt_4().gap_2();
        let fallback = inv.agents.first().map(|a| &a.agent_type);
        for (index, (o, loc)) in skill.observations.iter()
            .flat_map(|o| o.locations.iter().map(move |loc| (o, loc))).enumerate() {
            let allow = skill.scope == "global" && (skill.conflict || matches!(o.ownership.as_str(), "manual" | "agent_builtin"));
            let agent = loc.agent_types.first().or(fallback).filter(|_| allow);
            let row = h_flex().mt_1().gap_2().child(div().flex_1().text_size(px(10.)).text_color(c.muted_fg)
                .child(if loc.enabled { "已被 Agent 发现" } else { "未被 Agent 发现" }));
            let row = row.when_some(agent, |row, agent| {
                let action = Change::TakeOver(o.canonical_path.clone(), agent.clone());
                row.child(Button::new(("take-over", index)).small().outline().h_7().rounded_full()
                    .icon(Icon::from(IconName::ShieldCheck).size_3p5()).label("纳入管理")
                    .disabled(self.refreshing()).on_click(cx.listener(move |s, _, w, cx| {
                        s.confirm_inventory(action.clone(), w, cx);
                    })))
            });
            view = view.child(v_flex().min_w_0().border_l_2().border_color(c.border).pl_2()
                .child(div().font_family(cx.theme().mono_font_family.clone()).text_size(px(11.)).child(loc.path.clone()))
                .child(row));
        }
        view
    }
}
fn section(title: &'static str, cx: &App) -> Div {
    v_flex().flex_shrink_0().pt_3().text_xs().border_t_1().border_color(Colors::get(cx).border)
        .child(div().font_weight(FontWeight::MEDIUM).child(title))
}
