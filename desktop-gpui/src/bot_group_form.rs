use crate::choice_menu::ChoiceMenu;
use super::*;
use gpui_kit::component::checkbox::Checkbox;
const GROUP_LIMIT: usize = 80;
const BOT_LIMIT: usize = 48;
const DESCRIPTION_LIMIT: usize = 500;
pub(super) const PERSONA_LIMIT: usize = 4000;
const MODES: [(&str, &str); 3] =
    [("selected", "指定 Bot"), ("all", "全体成员"), ("mention", "仅 @ 提及成员")];

impl Form {
    fn field_problem(&self, name: &str, detail: &str) -> Option<(&Entity<InputState>, String)> {
        let profile = matches!(self.mode, Mode::Profile(_));
        let limit = if profile { BOT_LIMIT } else { GROUP_LIMIT };
        if name.is_empty() {
            Some((&self.name, "请填写名称。".to_owned()))
        } else if name.encode_utf16().count() > limit {
            Some((&self.name, format!("名称不能超过 {limit} 个字符。")))
        } else if profile && detail.encode_utf16().count() > DESCRIPTION_LIMIT {
            Some((&self.detail, format!("描述不能超过 {DESCRIPTION_LIMIT} 个字符。")))
        } else if self.mode == Mode::Group(None) && detail.is_empty() {
            Some((&self.detail, "请填写首个话题。".to_owned()))
        } else if self.mode == Mode::Group(None) && detail.encode_utf16().count() > GROUP_LIMIT {
            Some((&self.detail, format!("首个话题不能超过 {GROUP_LIMIT} 个字符。")))
        } else {
            None
        }
    }

    pub(super) fn checked_fields(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Option<(String, String)> {
        let name = self.name.read(cx).value().trim().to_owned();
        let detail = self.detail.read(cx).value().trim().to_owned();
        let Some((field, message)) = self.field_problem(&name, &detail) else {
            self.field_error = None;
            return Some((name, detail));
        };
        let field = field.clone();
        self.error = None;
        self.field_error = Some((field.entity_id(), message));
        if field.entity_id() == self.name.entity_id() {
            self.fields_scroll.scroll_to_top_of_item(0);
        } else if self.mode == Mode::Group(None) {
            self.fields_scroll.scroll_to_bottom();
        }
        field.update(cx, |input, cx| input.focus(w, cx));
        cx.notify();
        None
    }
    pub(super) fn group_fields(&self, s: &Workspace, id: Option<i32>, cx: &Context<Self>) -> Div {
        let mut view =
            v_flex().gap_4().w_full().min_w_0().child(
                v_flex().gap_2().child("群组名称").child(self.text_field(&self.name, "群组名称", cx)),
            );
        if let Some(id) = id {
            let Some(group) = s.bots.groups.iter().find(|g| g.id == id) else {
                return view.child("群聊已变化，请重新打开。");
            };
            return view.child(self.reply_fields(s, cx)).child(self.settings_members(s, group, cx));
        }
        let folders = s
            .projects
            .iter()
            .filter(|p| p.kind == "regular")
            .map(|p| (p.id, format!("{} · {}", p.name, p.path)))
            .collect();
        let folder = self.choice(
            ("工作文件夹", self.folder, folders),
            |f, id| {
                f.picked = None;
                f.folder = Some(id);
                f.error = None;
            },
            cx,
        );
        let hint = |text: &'static str| div().text_xs().text_color(cx.theme().muted_foreground).child(text);
        view = view.child(v_flex().gap_2().child("工作文件夹")
            .when(self.picked.is_some() || s.projects.iter().any(|p| p.kind == "regular"), |v| v.child(folder))
            .when(self.extended, |v| v.child(Button::new("pick-bot-workspace").outline().h_9().rounded_full()
                .label("添加工作区").disabled(self.saving).on_click(cx.listener(|f, _, _, cx| f.pick_workspace(cx))))
                .child(hint("新添加的目录仅供群聊使用，不会出现在项目列表。")))
            .when(!self.extended && self.folder.is_none(), |v| v.child(hint("请先添加工作区文件夹")))
            .child(hint("每个成员独享一个工作目录。Git 项目从当前提交创建独立工作树和分支，普通文件夹则为每位成员创建空目录。同一成员在本群的不同话题共用该目录。")));
        view.child(self.create_members(s, cx))
            .child(self.reply_fields(s, cx))
            .child(v_flex().gap_2().child("首个话题").child(self.text_field(&self.detail, "首个话题", cx)))
    }
    fn choice(
        &self,
        (label, current, items): (&'static str, Option<i32>, Vec<(i32, String)>),
        select: fn(&mut Self, i32),
        cx: &Context<Self>,
    ) -> AnyElement {
        let owner = cx.weak_entity();
        let name = items
            .iter()
            .find(|(id, _)| Some(*id) == current)
            .map_or_else(|| label.to_owned(), |(_, s)| s.clone());
        let name = if label == "工作文件夹" { self.picked.clone().unwrap_or(name) } else { name };
        Button::new(label)
            .outline()
            .h_9()
            .rounded(px(8.))
            .w_full()
            .min_w_0()
            .px_2()
            .justify_between()
            .disabled(self.saving || items.is_empty())
            .accessibility_label(format!("{label} {name}"))
            .tooltip(format!("{label} · {name}"))
            .child(div().min_w_0().truncate().child(name))
            .dropdown_caret(true)
            .choices(label, move |menu| {
                for (id, name) in &items {
                    let key = *id;
                    let owner = owner.clone();
                    menu.option(name.clone(), Some(key) == current, move |_, cx| {
                        let _ = owner.update(cx, |f, cx| {
                            select(f, key);
                            cx.notify();
                        });
                    });
                }
            })
            .into_any_element()
    }
    fn reply_fields(&self, s: &Workspace, cx: &Context<Self>) -> Div {
        let modes = MODES.iter().enumerate().map(|(i, (_, label))| (i as i32, (*label).to_owned())).collect();
        let current = MODES.iter().position(|(key, _)| *key == self.reply).map(|i| i as i32);
        let mode = self.choice(("回复模式", current, modes), |f, i| f.reply = MODES[i as usize].0.into(), cx);
        let fields = v_flex().gap_2().child("回复模式").child(mode);
        if self.reply != "selected" || (self.mode == Mode::Group(None) && self.members.len() < 2) {
            return fields;
        }
        let bots = s
            .bots
            .profiles
            .iter()
            .filter(|b| b.enabled && self.members.contains(&b.id))
            .map(|b| (b.id, b.name.clone()))
            .collect();
        fields.child("指定 Bot").child(self.choice(
            ("指定 Bot", self.selected, bots),
            |f, id| f.selected = Some(id),
            cx,
        ))
    }
    pub(super) fn toggle_member(&mut self, id: i32, cx: &mut Context<Self>) {
        if self.members.contains(&id) {
            self.members.retain(|b| *b != id);
            if self.selected == Some(id) {
                self.selected = self.members.first().copied();
            }
        } else if self.members.len() < MAX_MEMBERS {
            self.members.push(id);
            self.selected.get_or_insert(id);
        }
        cx.notify();
    }
    fn create_members(&self, s: &Workspace, cx: &Context<Self>) -> Div {
        let full = self.members.len() >= MAX_MEMBERS;
        let new_bot =
            Button::new("add-bot").small().ghost().h_8().px_3().rounded_full().text_sm()
                .label("新建 Bot").disabled(full || self.saving).on_click(
                cx.listener(|f, _, w, cx| {
                    let parent = cx.weak_entity();
                    let _ = f
                        .owner
                        .update(cx, |s, cx| s.open_bot_form((Mode::Profile(None), Some(parent)), w, cx));
                }),
            );
        let mut list = v_flex().w_full().gap_2();
        if !s.bots.profiles.iter().any(|b| b.enabled) {
            list = list.child(div().text_xs().text_color(cx.theme().muted_foreground).child("请先创建 Bot"));
        }
        for bot in s.bots.profiles.iter().filter(|b| b.enabled) {
            let id = bot.id;
            let chosen = self.members.contains(&id);
            let member = h_flex().w_full().min_w_0().gap_2()
                .child(avatar::badge(bot.avatar, false, cx))
                .child(div().min_w_0().truncate().child(bot.name.clone()))
                .child(div().ml_auto().text_xs().text_color(cx.theme().muted_foreground)
                    .child(s.bot_agent(bot)));
            list = list.child(
                Checkbox::new(("new-member", id as usize))
                    .accessibility_label(bot.name.clone())
                    .checked(chosen)
                    .disabled(self.saving || full && !chosen)
                    .child(member)
                    .on_click(cx.listener(move |f, _, _, cx| f.toggle_member(id, cx))),
            );
        }
        let rows = div().id("new-group-members").p_2().pr_3().child(list);
        let members = view::scroll_panel(&self.members_scroll, rows)
            .max_h(rems(10.)).rounded_md().border_1().border_color(cx.theme().border);
        v_flex().gap_2().child(h_flex().justify_between().child("成员").child(new_bot)).child(members)
    }
    fn settings_members(&self, s: &Workspace, group: &Group, cx: &Context<Self>) -> Div {
        let mut list = v_flex().gap_1().border_1().border_color(cx.theme().border).rounded_md().p_2();
        for m in &group.members {
            let bot = m.bot.id;
            let description = v_flex()
                .min_w_0()
                .flex_1()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(div().truncate().text_sm().text_color(cx.theme().foreground).child(m.bot.name.clone()))
                .child(div().truncate().child(m.bot.description.clone()))
                .children(m.workspace.as_ref().map(|space| {
                    let branch = space.branch.as_ref().map_or(String::new(), |b| format!("{b} · "));
                    div().truncate().child(format!("{branch}{}", space.path))
                }));
            list = list.child(
                h_flex().gap_3().min_h(rems(2.25)).child(description).child(
                    Button::new(("remove-member", bot as usize))
                        .small()
                        .ghost()
                        .icon(IconName::X)
                        .disabled(self.saving || group.members.len() <= 1)
                        .accessibility_label(format!("移除成员 {}", m.bot.name))
                        .size_8().rounded_full()
                        .tooltip(if group.members.len() == 1 { "群聊至少需要一名成员" } else { "移除成员" })
                        .on_click(cx.listener(move |f, _, w, cx| f.update_member((bot, true), w, cx))),
                ),
            );
        }
        let view = v_flex().gap_2().child("成员").child(list);
        let addable: Vec<_> = s
            .bots
            .profiles
            .iter()
            .filter(|b| b.enabled && !group.contains(b.id))
            .map(|b| (b.id, b.name.clone()))
            .collect();
        let Some(first) = addable.first() else { return view };
        let id = self.adding.filter(|id| addable.iter().any(|(i, _)| i == id)).unwrap_or(first.0);
        let picker = self.choice(("添加成员", Some(id), addable), |f, id| f.adding = Some(id), cx);
        view.child(
            h_flex().gap_2().child(div().flex_1().min_w_0().child(picker)).child(
                Button::new("add-member")
                    .outline()
                    .small()
                    .icon(IconName::Plus)
                    .label("添加成员")
                    .disabled(self.saving || group.members.len() >= MAX_MEMBERS)
                    .on_click(cx.listener(move |f, _, w, cx| f.update_member((id, false), w, cx))),
            ),
        )
    }
    fn update_member(&mut self, (bot, remove): (i32, bool), _: &mut Window, cx: &mut Context<Self>) {
        let Mode::Group(Some(id)) = self.mode else { return };
        let Some(owner) = self.owner.upgrade() else { return };
        if self.saving || owner.read(cx).controls.epoch != self.account {
            return;
        }
        let Some(api) = owner.read(cx).api.clone() else {
            return;
        };
        let command = if remove { "remove_bot_group_member" } else { "add_bot_group_member" };
        self.saving = true;
        self.error = None;
        cx.notify();
        cx.spawn(async move |form, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Group>(command, json!({"input":{"groupId":id,"botId":bot}})) })
                .await;
            let _ = form.update(cx, |f, cx| {
                f.saving = false;
                cx.notify();
                if owner.read(cx).controls.epoch != f.account {
                    return;
                }
                match result {
                    Ok(group) if group.id == id => {
                        f.members = group.members.iter().map(|m| m.bot.id).collect();
                        f.selected = group.selected_bot_id;
                        f.adding = None;
                        owner.update(cx, |s, cx| s.accept_group(group, cx));
                    }
                    Ok(_) => f.error = Some("群聊已变化，请重新打开。".into()),
                    Err(error) => {
                        eprintln!("群成员更新失败，操作={command}");
                        f.error = Some(error);
                    }
                }
            });
        })
        .detach();
    }
}
