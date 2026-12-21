use super::*;
use crate::composer_dropdown::{radio, secondary, Menu};
use gpui_kit::component::popover::{Popover, PopoverState};

impl Workspace {
    pub(super) fn group_menu(
        &self,
        group: &Group,
        (topic, narrow): (i32, bool),
        cx: &Context<Self>,
    ) -> AnyElement {
        let count = format!("成员 {}", group.members.len());
        let tight = self.bots.tight;
        let owner = cx.weak_entity();
        let trigger = Button::new("bot-members")
            .small()
            .h_8()
            .rounded_full()
            .px_3()
            .when(narrow, |b| b.h(px(30.)).px(px(6.)))
            .custom(crate::composer_dropdown::trigger_style(cx))
            .gap_1()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .accessibility_label(count.clone())
            .when(!narrow, |b| b.child(faces(group, cx)))
            .map(|b| {
                if tight {
                    b.gap(px(3.))
                        .tooltip(count)
                        .child(Icon::from(IconName::UsersRound).size(px(16.)))
                        .child(div().text_xs().child(group.members.len().to_string()))
                } else {
                    b.child(div().text_xs().child(count))
                }
            })
            .child(Icon::from(IconName::ChevronDown).size_3());
        Popover::new(("group-menu", topic as usize))
            .anchor(Anchor::TopRight)
            .appearance(false)
            .trigger(trigger)
            .content(move |_, w, cx| member_list((owner.clone(), topic), w, cx))
            .into_any_element()
    }
}

fn faces(group: &Group, cx: &App) -> Div {
    let mut faces = h_flex().mr_1();
    for (i, member) in group.members.iter().take(3).enumerate() {
        let hint = member.bot.name.clone();
        let face = h_flex()
            .id(("bot-avatar", i))
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
            .size_6()
            .justify_center()
            .rounded_full()
            .when(i > 0, |v| v.ml(rems(-0.375)))
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().border)
            .child(avatar::badge(member.bot.avatar, false, cx));
        faces = faces.child(face);
    }
    faces
}

type Target = (WeakEntity<Workspace>, i32);

struct MemberRow {
    id: i32,
    name: String,
    avatar: Option<usize>,
    enabled: bool,
    agent: String,
}

fn member_list(
    (owner, topic): (WeakEntity<Workspace>, i32),
    w: &mut Window,
    cx: &mut Context<PopoverState>,
) -> AnyElement {
    let Some(workspace) = owner.upgrade() else { return div().into_any_element() };
    let s = workspace.read(cx);
    let Some(group) = s.bots.group(topic) else { return div().into_any_element() };
    let members = member_rows(s, group);
    let mut menu = Menu::default();
    let target = (owner, topic);
    if !members.is_empty() {
        menu.heading("提及成员", cx);
        for m in &members {
            let row = m.mention(&menu, &target, cx);
            menu.push(row, w, cx);
        }
        menu.separator(cx);
        menu.heading("编辑 Bot", cx);
        for m in members {
            let row = m.edit(&menu, &target, cx);
            menu.push(row, w, cx);
        }
        menu.separator(cx);
    }
    for (label, icon, mode) in [
        ("新建 Bot", IconName::Plus, dialog::Mode::Profile(None)),
        ("管理 Bot", IconName::Settings2, dialog::Mode::Manage),
    ] {
        let row = menu
            .row(label, cx, open_dialog(&target, mode))
            .child(
                h_flex().size_5().justify_center().child(Icon::from(icon).size_4().text_color(secondary(cx))),
            )
            .child(label);
        menu.push(row, w, cx);
    }
    menu.render(("群聊成员", 15., 0.7), w, cx)
}

impl MemberRow {
    fn mention(&self, menu: &Menu, target: &Target, cx: &Context<PopoverState>) -> gpui_kit::base::Button {
        let (owner, topic) = target.clone();
        let id = self.id;
        let label = format!("@{}", self.name);
        menu.row(label.clone(), cx, move |w, cx| {
            let _ = owner.update(cx, |s, cx| {
                if s.displayed_topic() != Some(topic) {
                    return;
                }
                let Some(group) = s.bots.group(topic) else { return };
                if let Some(m) = group.members.iter().find(|m| m.bot.id == id && m.bot.enabled) {
                    s.mention_bot(Some(m.bot.clone()), w, cx);
                }
            });
        })
        .disabled(!self.enabled)
        .child(avatar::member_label((self.avatar, label, self.agent.clone()), cx))
    }
    fn edit(self, menu: &Menu, target: &Target, cx: &Context<PopoverState>) -> gpui_kit::base::Button {
        let edit = open_dialog(target, dialog::Mode::Profile(Some(self.id)));
        menu.row(format!("编辑 Bot {}", self.name), cx, edit)
            .child(avatar::badge(self.avatar, false, cx))
            .child(div().flex_1().min_w_0().truncate().child(self.name))
            .child(Icon::from(IconName::Pencil).size(rems(0.875)).text_color(secondary(cx)))
    }
}

fn open_dialog(target: &Target, mode: dialog::Mode) -> impl Fn(&mut Window, &mut App) + 'static {
    let (owner, topic) = target.clone();
    move |w, cx| {
        let _ = owner.update(cx, |s, cx| {
            if s.displayed_topic() == Some(topic) {
                s.bot_dialog(mode, w, cx);
            }
        });
    }
}

fn member_rows(s: &Workspace, group: &Group) -> Vec<MemberRow> {
    group
        .members
        .iter()
        .map(|m| MemberRow {
            id: m.bot.id,
            name: m.bot.name.clone(),
            avatar: m.bot.avatar,
            enabled: m.bot.enabled,
            agent: s.bot_agent(&m.bot),
        })
        .collect()
}

pub(super) fn reply_options(
    (owner, group): (&WeakEntity<Workspace>, i32),
    w: &mut Window,
    cx: &mut Context<PopoverState>,
) -> AnyElement {
    let Some(workspace) = owner.upgrade() else { return div().into_any_element() };
    let s = workspace.read(cx);
    let Some(g) = s.displayed_topic().and_then(|t| s.bots.group(t)).filter(|g| g.id == group) else {
        return div().into_any_element();
    };
    let members = member_rows(s, g);
    let (mode, selected) = (g.reply_mode.clone(), g.selected_bot_id);
    let mut menu = Menu::default();
    menu.heading("回复模式", cx);
    let change = |mode: &'static str, bot: Option<i32>, checked: bool| {
        let owner = owner.clone();
        move |_: &mut Window, cx: &mut App| {
            if !checked {
                let _ = owner.update(cx, |s, cx| s.change_reply((group, mode, bot), cx));
            }
        }
    };
    for MemberRow { id, avatar, name, agent, .. } in members.into_iter().filter(|m| m.enabled) {
        let checked = mode == "selected" && selected == Some(id);
        let row = menu
            .row(name.clone(), cx, change("selected", Some(id), checked))
            .child(avatar::member_label((avatar, name, agent), cx));
        menu.push(radio(row, checked, cx), w, cx);
    }
    menu.separator(cx);
    for (value, label, icon) in
        [("all", "全体成员", IconName::UsersRound), ("mention", "仅 @ 提及成员", IconName::AtSign)]
    {
        let checked = mode == value;
        let row = menu
            .row(label, cx, change(value, None, checked))
            .child(
                h_flex().size_5().justify_center().child(Icon::from(icon).size_4().text_color(secondary(cx))),
            )
            .child(div().flex_1().min_w_0().truncate().child(label));
        menu.push(radio(row, checked, cx), w, cx);
    }
    menu.render(("回复模式", 15., 0.6), w, cx)
}

pub(super) fn settings_options(
    (owner, ids, selected): (&WeakEntity<Workspace>, &[i32], i32),
    w: &mut Window,
    cx: &mut Context<PopoverState>,
) -> AnyElement {
    let Some(workspace) = owner.upgrade() else { return div().into_any_element() };
    let s = workspace.read(cx);
    let Some(topic) = s.displayed_topic() else { return div().into_any_element() };
    let Some(group) = s.bots.group(topic) else { return div().into_any_element() };
    let mut menu = Menu::default();
    for member in member_rows(s, group).into_iter().filter(|m| m.enabled && ids.contains(&m.id)) {
        let owner = owner.clone();
        let MemberRow { id, avatar, name, agent, .. } = member;
        let row = menu
            .row(format!("{name} · {agent}"), cx, move |_, cx| {
                let _ = owner.update(cx, |s, cx| {
                    if s.displayed_topic() == Some(topic) {
                        s.bots.editing = Some(id);
                        cx.notify();
                    }
                });
            })
            .child(avatar::member_label((avatar, name, agent), cx));
        menu.push(radio(row, selected == id, cx), w, cx);
    }
    menu.render(("调整成员的智能体设置", 15., 0.6), w, cx)
}
