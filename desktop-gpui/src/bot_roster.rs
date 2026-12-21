use super::*;
use crate::{appearance::Colors, sidebar_controls::icon};
use gpui_kit::component::tooltip::Tooltip;

impl Form {
    pub(super) fn roster(&self, s: &Workspace, cx: &Context<Self>) -> Div {
        let invite = self.mode == Mode::Invite;
        let mut list = v_flex().min_w_0().when(invite, |v| v.gap_1());
        let keyword = self.name.read(cx).value().trim().to_lowercase();
        let mut rows = Vec::new();
        for bot in &s.bots.profiles {
            let agent = s.bot_agent(bot);
            if invite
                && !keyword.is_empty()
                && ![&bot.name, &bot.description, &agent]
                    .iter()
                    .any(|text| text.to_lowercase().contains(&keyword))
            {
                continue;
            }
            let group = s.bots.joined.as_ref().filter(|g| g.contains(bot.id)).map(|g| g.id);
            rows.push((bot, agent, group));
        }
        if invite {
            rows.sort_by_key(|(_, _, group)| group.is_none());
        }
        if rows.is_empty() {
            let hint = if s.bots.loading {
                "正在加载…"
            } else if !invite {
                "还没有 Bot"
            } else if s.bots.profiles.is_empty() {
                "请先创建 Bot"
            } else {
                "没有匹配的 Bot"
            };
            return list.child(
                div()
                    .py_4()
                    .text_center()
                    .text_color(cx.theme().muted_foreground)
                    .child(hint),
            );
        }
        for (index, (bot, agent, group)) in rows.into_iter().enumerate() {
            let row = if invite {
                self.invite_row((bot, agent, group), s, cx)
            } else {
                self.manage_row((bot, index > 0), s.bots.saving, cx)
            };
            list = list.child(row);
        }
        list
    }

    fn manage_row(&self, (bot, border): (&Profile, bool), busy: bool, cx: &Context<Self>) -> Div {
        let id = bot.id;
        let colors = Colors::get(cx);
        let edit = gpui_kit::base::Button::new(("edit-bot", id as usize))
            .accessibility_label(format!("编辑 {}", bot.name))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .justify_start()
            .gap_2()
            .p_2()
            .rounded(px(8.))
            .hover(move |v| v.bg(colors.muted))
            .focus_visible(move |v| v.bg(colors.muted))
            .disabled(busy)
            .child(avatar::badge(bot.avatar, false, cx))
            .child(div().min_w_0().truncate().child(bot.name.clone()))
            .on_click(cx.listener(move |f, _, w, cx| f.edit_profile(Some(id), w, cx)));
        let delete = Button::new(("delete-bot", id as usize))
            .ghost()
            .size_8()
            .rounded_full()
            .icon(icon(include_bytes!("../assets/dialog/Trash2.svg"), 16.).text_color(colors.danger()))
            .tooltip("删除 Bot")
            .accessibility_label(format!("删除「{}」？", bot.name))
            .disabled(busy)
            .on_click(cx.listener(move |f, _, w, cx| f.request_delete(id, w, cx)));
        h_flex()
            .gap_2()
            .py_1()
            .min_w_0()
            .when(border, |v| v.border_t_1().border_color(colors.border))
            .child(edit)
            .child(delete)
    }

    fn invite_row(
        &self,
        (bot, agent, group): (&Profile, String, Option<i32>),
        s: &Workspace,
        cx: &Context<Self>,
    ) -> Div {
        let c = Colors::get(cx);
        let info = Self::invite_info((bot, group.is_some()), agent, cx);
        let busy = s.bots.saving || s.pending || s.busy;
        h_flex()
            .gap_3()
            .p_2()
            .rounded(px(10.))
            .min_w_0()
            .hover(move |v| v.bg(c.muted.opacity(0.6)))
            .child(
                h_flex()
                    .size_9()
                    .justify_center()
                    .flex_shrink_0()
                    .rounded_full()
                    .border_1()
                    .border_color(c.border)
                    .bg(c.background)
                    .child(avatar::badge(bot.avatar, false, cx)),
            )
            .child(info)
            .child(self.member_actions((bot, group), busy, cx))
    }

    fn member_actions(&self, (bot, group): (&Profile, Option<i32>), busy: bool, cx: &Context<Self>) -> Div {
        let id = bot.id;
        let toggle = Button::new(("toggle-bot", id as usize))
            .disabled(busy || (group.is_none() && !bot.enabled))
            .rounded_full()
            .on_click(cx.listener(move |f, _, w, cx| {
                let _ = f.owner.update(cx, |s, cx| {
                    if s.controls.epoch == f.account {
                        s.change_bot((group, id, group.is_some()), w, cx);
                    }
                });
            }));
        let row = h_flex().gap_1().flex_shrink_0();
        if group.is_none() {
            return row.child(
                toggle
                    .small()
                    .outline()
                    .h_8()
                    .label(if bot.enabled { "加入" } else { "不可用" })
                    .tooltip(if bot.enabled { format!("加入 {}", bot.name) } else { "此 Bot 已停用".into() })
                    .accessibility_label(format!("加入 {}", bot.name)),
            );
        }
        row.child(
            Button::new(("mention-bot", id as usize))
                .small()
                .ghost()
                .h_8()
                .rounded_full()
                .icon(Icon::from(IconName::AtSign).size_3p5())
                .label("提及成员")
                .disabled(busy || !bot.enabled)
                .on_click(cx.listener(move |f, _, w, cx| f.address(id, w, cx))),
        )
        .child(
            toggle
                .ghost()
                .size_8()
                .icon(icon(include_bytes!("../assets/dialog/X.svg"), 16.))
                .accessibility_label(format!("移除 {}", bot.name))
                .tooltip("移除成员"),
        )
    }

    fn address(&self, id: i32, w: &mut Window, cx: &mut Context<Self>) {
        let _ = self.owner.update(cx, |s, cx| {
            if s.controls.epoch != self.account || s.pending || s.busy || s.bots.saving {
                return;
            }
            let Some(group) = s.bots.joined.as_ref().filter(|g| g.contains(id)) else {
                return;
            };
            let Some(bot) = group.members.iter().find(|m| m.bot.id == id && m.bot.enabled) else {
                return;
            };
            let bot = bot.bot.clone();
            self.close(w, cx);
            s.mention_bot(Some(bot), w, cx);
        });
    }

    pub(super) fn request_delete(&self, id: i32, w: &mut Window, cx: &mut Context<Self>) {
        let _ = self.owner.update(cx, |s, cx| {
            if self.account == s.controls.epoch && !self.saving {
                let parent = if self.mode == Mode::Profile(Some(id)) {
                    self.modal.clone()
                } else {
                    None
                };
                s.confirm_profile_delete(id, (parent, w), cx);
            }
        });
    }

    pub(super) fn add_button(&self, busy: bool, cx: &Context<Self>) -> Button {
        Button::new("add-bot")
            .w_full()
            .h_9()
            .rounded_full()
            .when(self.mode == Mode::Manage, |b| b.primary())
            .when(self.mode == Mode::Invite, |b| b.outline())
            .icon(icon(include_bytes!("../assets/settings/Plus.svg"), 16.))
            .label("新建 Bot")
            .disabled(busy)
            .on_click(cx.listener(|f, _, w, cx| f.edit_profile(None, w, cx)))
    }

    fn edit_profile(&self, id: Option<i32>, w: &mut Window, cx: &mut Context<Self>) {
        let parent = (self.mode == Mode::Invite).then(|| cx.weak_entity());
        let _ = self.owner.update(cx, |s, cx| {
            if self.account == s.controls.epoch && !s.bots.saving {
                s.open_bot_form((Mode::Profile(id), parent), w, cx);
            }
        });
    }
    fn invite_info((bot, joined): (&Profile, bool), agent: String, cx: &App) -> Div {
        let c = Colors::get(cx);
        let hint = bot.name.clone();
        let description = if bot.description.is_empty() {
            agent
        } else {
            format!("{agent} · {}", bot.description)
        };
        let title = h_flex()
            .gap_1p5()
            .min_w_0()
            .child(
                div()
                    .id(("bot-title", bot.id as usize))
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(hint.clone())
                    .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx)),
            )
            .when(joined, |row| {
                row.child(icon(include_bytes!("../assets/account/Check.svg"), 14.).text_color(c.primary))
            });
        v_flex().flex_1().min_w_0().child(title)
            .child(div().id(("bot-description",bot.id as usize)).min_w_0().truncate()
                .text_xs().text_color(c.muted_fg).child(description.clone())
                .tooltip(move |w,cx| Tooltip::new(description.clone()).build(w,cx)))
    }
}
