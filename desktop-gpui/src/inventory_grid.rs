use super::*;
use gpui_kit::base::Button as Bare;

const COLUMN_REM: f32 = 15.;
const GAP_REM: f32 = 0.75;
const CARD_HEIGHT: f32 = 208.;

impl Market {
    pub(super) fn inventory_grid(&self, inv: &Inventory, query: &str, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let rows: Vec<_> = inv.skills.iter().enumerate().filter_map(|(i, skill)| {
            let enabled = self.source != "enabled" || skill.agent_states.iter().any(|s| s.actual_enabled);
            (enabled && skill.search.contains(query)).then_some(i)
        }).collect();
        if rows.is_empty() {
            return v_flex().flex_1().min_h_0().justify_center().items_center().gap_2()
                .child(Icon::from(IconName::Search).size_6().text_color(c.muted_fg))
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).child("本机没有匹配的 Skill"));
        }
        let columns = inv.columns;
        let header = h_flex().h_8().px_5().pb_1().items_end().text_size(px(10.)).text_color(c.muted_fg)
            .child(format!("{} 项技能", rows.len()));
        let owner = cx.weak_entity();
        let list = uniform_list("inventory-skills", rows.len().div_ceil(columns), move |range, _, cx| {
            let Some(market) = owner.upgrade() else { return Vec::new() };
            let state = market.read(cx);
            let Some(inv) = &state.inventory else { return Vec::new() };
            range.map(|row| {
                let cells = rows.iter().skip(row * columns).take(columns)
                    .filter_map(|i| inv.skills.get(*i).map(|s| (*i, s)));
                state.skill_row((inv, cells, columns), &owner, cx)
            }).collect::<Vec<_>>()
        }).track_scroll(&inv.scroll);
        let owner = cx.weak_entity();
        let grid = div().flex_1().min_h_0().min_w_0().px_5().pt_5().child(list.size_full())
            .on_children_prepainted(move |bounds, w, cx| {
                let Some(child) = bounds.first() else { return };
                let width = f32::from(child.size.width) / f32::from(w.rem_size());
                let next = (((width + GAP_REM) / (COLUMN_REM + GAP_REM)).floor() as usize).max(1);
                if next == columns { return; }
                let owner = owner.clone();
                w.defer(cx, move |_, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        if let Some(inv) = &mut s.inventory { inv.columns = next; cx.notify(); }
                    });
                });
            });
        v_flex().flex_1().min_h_0().child(header)
            .when_some(inv.budget.as_ref(), |v, b| v.child(div().border_b_1().border_color(c.border)
                .px_5().py_2().text_size(px(11.)).text_color(c.muted_fg).bg(c.muted.opacity(0.2))
                .child(format!("最高 Agent 路由预算：{}/{} 字符 · {} 个 Skill", b.used_chars, b.soft_limit_chars, b.skill_count))))
            .child(grid)
    }

    fn skill_row<'a>(&self, (inv, cells, columns): (&Inventory, impl Iterator<Item=(usize, &'a Skill)>, usize),
        owner: &WeakEntity<Market>, cx: &App) -> Div {
        let mut row = h_flex().w_full().min_w_0().items_stretch().gap_3().pb_3();
        let mut used = 0;
        for (index, skill) in cells {
            let selected = inv.selected.as_ref().is_some_and(|(scope,id)| scope == &skill.scope && id == &skill.skill_id);
            row = row.child(self.skill_card((skill, index, selected), owner, cx));
            used += 1;
        }
        for _ in used..columns { row = row.child(div().flex_1().min_w_0().px(px(18.))); }
        row
    }

    fn skill_card(&self, (skill, index, selected): (&Skill, usize, bool), owner: &WeakEntity<Market>, cx: &App) -> Div {
        let c = Colors::get(cx);
        let key = skill.key();
        let open = owner.clone();
        let button = Bare::new(("local-skill", index))
            .accessibility_label(format!("打开 {} 的详情", skill.name)).selected(selected)
            .flex().flex_col().items_start().justify_start().flex_1().min_w_0().min_h_0().w_full()
            .overflow_hidden().cursor_pointer()
            .focus_visible(move |b| b.shadow(vec![BoxShadow::new(px(0.), px(0.), c.primary.opacity(0.5))
                .spread_radius(px(2.))]))
            .child(skill_title(skill, cx))
            .child(h_flex().mt_2p5().h_5().when(skill.local_only, |v| v.child(
                div().px_2().text_xs().rounded_full().bg(c.muted).child("仅本地"))))
            .child(div().mt_2().w_full().h_10().text_xs().line_height(rems(1.25)).text_color(c.muted_fg)
                .line_clamp(2).overflow_hidden().child(skill.description().to_owned()))
            .on_click(move |_, w, cx| {
                let _ = open.update(cx, |m, cx| m.open_local_skill(key.clone(), w, cx));
            });
        v_flex().group("inventory-card").flex_1().min_w_0().h(px(CARD_HEIGHT)).p(px(17.))
            .rounded(px(10.)).border_1().border_color(c.border).bg(c.background)
            .hover(move |v| v.border_color(c.foreground.opacity(0.25)))
            .when(selected, |v| v.shadow(vec![BoxShadow::new(px(0.),px(0.),c.border).spread_radius(px(1.))]))
            .child(button).child(self.skill_footer((skill, index), owner, cx))
    }

    fn skill_footer(&self, (skill, index): (&Skill, usize), owner: &WeakEntity<Market>, cx: &App) -> Div {
        let c = Colors::get(cx);
        let enabled = skill.agent_states.iter().filter(|v| v.actual_enabled).count();
        let scope = if skill.scope == "project" { "当前工作区" } else { "全局" };
        let target = skill.item();
        let owner = owner.clone();
        h_flex().min_w_0().border_t_1().border_color(c.border).mt_2p5().pt_2p5().gap_2()
            .child(div().flex_1().truncate().text_size(px(10.)).text_color(c.muted_fg)
                .child(format!("{scope} · {enabled}/{} 个 Agent", skill.agent_states.len())))
            .child(Button::new(("inventory-use", index)).small().ghost().size_6().rounded_full()
                .icon(Icon::from(IconName::MessageSquareText).size_3p5())
                .disabled(self.reference.busy() || self.refreshing())
                .tooltip("用于当前对话").accessibility_label("用于当前对话")
                .on_click(move |_, w, cx| {
                    let _ = owner.update(cx, |m, cx| m.apply_reference((target.clone(), None), w, cx));
                }))
    }
}

fn skill_title(skill: &Skill, cx: &App) -> Div {
    let c = Colors::get(cx);
    let glyph = match skill.status.as_str() {
        "conflict" | "blocked" | "unreadable" => IconName::TriangleAlert,
        "duplicate" => IconName::Copy,
        "agent_builtin" => IconName::Bot,
        _ => IconName::Package,
    };
    h_flex().w_full().min_w_0().items_start().gap_3()
        .child(h_flex().size_10().flex_shrink_0().rounded(px(8.)).justify_center()
            .border_1().border_color(c.border).bg(c.muted.opacity(0.35)).child(Icon::from(glyph).size_4()))
        .child(v_flex().flex_1().min_w_0().gap_0p5()
            .child(div().truncate().text_sm().font_weight(FontWeight::SEMIBOLD).child(skill.name.clone()))
            .child(div().truncate().text_size(px(10.)).text_color(c.muted_fg).child(skill.skill_id.clone())))
        .child(div().relative().flex_shrink_0()
            .group_hover("inventory-card", |v| v.left(px(2.)).top(px(-2.)))
            .child(Icon::from(IconName::ArrowUpRight).size_3p5().text_color(c.muted_fg.opacity(0.7))))
}
