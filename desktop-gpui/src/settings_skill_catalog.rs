use super::*;
#[path = "settings_skill_order.rs"]
mod order;

impl SkillPack {
    pub(super) fn catalog_view(&self, cx: &Context<Self>) -> Div {
        let query = self.search.read(cx).value().trim().to_lowercase();
        let states = self.state["skills"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let enabled = self.state["allEnabled"] == true;
        let ready = states.iter().any(|s| s["ready"] == true);
        let c = Colors::get(cx);
        let all = h_flex()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .line_height(rems(1.25))
                    .font_weight(FontWeight::MEDIUM)
                    .child(label(&["SkillMatrix", "columnMenu", "enableAll"])),
            )
            .child(
                Switch::new("all-managed-skills")
                    .checked(enabled)
                    .accessibility_label("全部启用技能")
                    .disabled(self.busy || !self.loaded || (!enabled && !ready))
                    .on_click(cx.listener(|s, enabled, _, cx| {
                        s.run(
                            (
                                "managed_skills_set_global_enabled",
                                json!({"family":s.family.key(),"enabled":enabled}),
                            ),
                            cx,
                        )
                    })),
            );
        let controls = h_flex()
            .mb_3()
            .gap_3()
            .justify_between()
            .child(
                Input::new(&self.search).bg(cx.theme().input.opacity(0.3))
                    .max_w(rems(20.))
                    .h_9()
                    .rounded(px(26.))
                    .aria_label("搜索技能"),
            )
            .child(all);
        let mut rows = v_flex();
        let mut skills: Vec<_> = self
            .skills
            .iter()
            .filter(|s| {
                [
                    string(s, "id").to_owned(),
                    localized(&s["displayName"]),
                    localized(&s["description"]),
                ]
                .iter()
                .any(|text| text.to_lowercase().contains(&query))
            })
            .collect();
        skills.sort_by(|a, b| {
            category_order(category(a))
                .cmp(&category_order(category(b)))
                .then_with(|| {
                    order::compare(&localized(&a["displayName"]), &localized(&b["displayName"]))
                })
        });
        let mut previous = "";
        for (index, skill) in skills.iter().enumerate() {
            let group = category(skill);
            if group != previous {
                rows = rows.child(
                    div()
                        .px_3()
                        .py_2()
                        .text_xs()
                        .line_height(rems(1.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.muted_fg)
                        .bg(c.muted.opacity(0.35))
                        .border_b_1()
                        .border_color(c.border)
                        .child(category_name(group).to_owned()),
                );
                previous = group;
            }
            rows = rows.child(self.skill_row((index, skill), states, cx));
        }
        if skills.is_empty() {
            rows = rows.child(
                form::status(
                    if self.loaded {
                        "没有匹配的技能。"
                    } else {
                        "等待加载技能…"
                    },
                    false,
                    cx,
                )
                .p_4(),
            );
        }
        v_flex().size_full().min_w_0().child(controls).child(
            div()
                .id("managed-skill-catalog")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .border_1()
                .border_color(c.border)
                .bg(c.panel)
                .rounded(rems(0.625))
                .overflow_hidden()
                .child(rows),
        )
    }
    fn skill_row(
        &self,
        (index, skill): (usize, &Value),
        states: &[Value],
        cx: &Context<Self>,
    ) -> Div {
        let id = string(skill, "id").to_owned();
        let state = states.iter().find(|s| s["skillId"] == id);
        let ready = state.map_or(skill["installedCentrally"] == true, |s| s["ready"] == true);
        let enabled = state.is_some_and(|s| s["enabled"] == true);
        let mut name = localized(&skill["displayName"]);
        if name.is_empty() {
            name = id.clone();
        }
        let detail = (
            id.clone(),
            name.clone(),
            skill["installedCentrally"] == true,
        );
        let c = Colors::get(cx);
        let description = if self.family == Family::Internet {
            if skill["source"] == "agent_reach" {
                "Agent Reach".into()
            } else {
                "OpenCLI".into()
            }
        } else {
            localized(&skill["description"])
        };
        let title = gpui_kit::base::Button::new(("skill-content", index))
            .accessibility_label(name.clone())
            .flex()
            .justify_start()
            .items_stretch()
            .flex_1()
            .min_w_0()
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .items_start()
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(name.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .line_height(rems(1.))
                            .text_color(c.muted_fg)
                            .truncate()
                            .child(description),
                    ),
            )
            .on_click(cx.listener(move |s, _, w, cx| s.open_detail(detail.clone(), w, cx)));
        let toggle = Switch::new(("skill-enabled", index))
            .checked(enabled)
            .accessibility_label(format!("启用{name}"))
            .disabled(self.busy || (!ready && !enabled))
            .on_click(cx.listener(move |s, enabled, _, cx| {
                s.run(
                    (
                        "managed_skills_set_skill_enabled",
                        json!({"family":s.family.key(),"skillId":id,"enabled":enabled}),
                    ),
                    cx,
                );
            }));
        h_flex()
            .min_h(rems(3.5))
            .px_3()
            .py_2()
            .gap_3()
            .border_b_1()
            .border_color(c.border)
            .child(title)
            .when(self.family == Family::Office && !ready, |v| {
                v.child(form::status("未同步", false, cx).text_size(rems(0.625)))
            })
            .child(toggle)
    }

    fn open_detail(
        &mut self,
        (id, title, ready): (String, String, bool),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let api = self.api.clone();
        let command = if self.family == Family::Office {
            "officecli_skill_read_content"
        } else {
            "internet_tools_read_skill"
        };
        let description=self.skills.iter().find(|skill|skill["id"]==id).map(|skill|localized(&skill["description"])).unwrap_or_default();
        let ready=self.family!=Family::Office || ready;
        let detail = cx.new(|cx| Detail::new(api, command, id, ready, cx));
        self.detail = Some(detail.clone());
        let owner = cx.weak_entity();
        w.open_sheet(cx, move |sheet, w, cx| {
            sheet
                .title(v_flex().gap_1().child(div().text_base().line_height(rems(1.5)).font_weight(FontWeight::SEMIBOLD).child(title.clone()))
                    .child(form::status(&description,false,cx).text_sm().line_height(rems(1.25))))
                .size(w.viewport_size().width.min(px(680.)))
                .child(detail.clone())
                .on_close({
                    let owner = owner.clone();
                    move |_, _, cx| {
                        let _ = owner.update(cx, |s, _| s.detail = None);
                    }
                })
        });
    }
}
fn localized(value: &Value) -> String {
    value
        .as_str()
        .or_else(|| value["zh"].as_str())
        .or_else(|| value["zh-CN"].as_str())
        .or_else(|| value["zh_cn"].as_str())
        .or_else(|| value["en"].as_str())
        .unwrap_or_default()
        .into()
}
fn category(skill: &Value) -> &str {
    skill["category"]
        .as_str()
        .unwrap_or_else(|| string(skill, "source"))
}
fn category_order(key: &str) -> usize {
    [
        "general",
        "presentations",
        "documents",
        "spreadsheets",
        "agent_reach",
        "opencli",
    ]
    .iter()
    .position(|k| *k == key)
    .unwrap_or(usize::MAX)
}
fn category_name(key: &str) -> &str {
    match key {
        "general" => "通用",
        "presentations" => "演示文稿",
        "documents" => "文档",
        "spreadsheets" => "电子表格",
        "agent_reach" => "Agent Reach",
        "opencli" => "OpenCLI",
        _ => key,
    }
}
