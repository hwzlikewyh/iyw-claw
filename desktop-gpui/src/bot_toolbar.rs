use super::*;
use crate::{
    model_picker::Member as Recipient, selector_data::Selection, selector_state::Scope,
};
use gpui_kit::component::menu::PopupMenu;

const COMPACT_WIDTH: f32 = 30.;
const TIGHT_WIDTH: f32 = 14.;

impl Workspace {
    pub(super) fn member_for_picker(&self, (topic, id): Recipient, agent: &str) -> Option<&Profile> {
        let group = self.bots.group(topic)?;
        group.members.iter().map(|m| &m.bot).find(|b| b.id == id && b.agent_type == agent && b.enabled)
    }
    pub(crate) fn picker_selection(&self, target: Option<Recipient>, scope: &Scope) -> Selection {
        let Some(pair) = target else { return self.selector_selection() };
        self.member_for_picker(pair, &scope.0).map(|bot| self.bot_selection(pair.0, bot)).unwrap_or_default()
    }
    pub(crate) fn picker_active(&self, target: Option<Recipient>, scope: &Scope) -> bool {
        match target {
            Some(pair) => self.bot_picker_active(pair) && self.member_for_picker(pair, &scope.0).is_some(),
            None => self.selector_scope() == *scope && self.displayed_topic().is_none() && self.chat_recipient().is_none(),
        }
    }
    pub(crate) fn set_bot_model(
        &mut self,
        (target, agent): (Recipient, String),
        (model, option): (String, Option<(String, String)>),
        cx: &mut Context<Self>,
    ) {
        if !self.bot_picker_active(target) {
            return;
        }
        let Some(bot) = self.member_for_picker(target, &agent) else { return };
        let scope = (agent.clone(), None);
        let mut value = self.controls.model_choice(&scope, &model, self.bot_selection(target.0, bot));
        let Some(row) =
            self.controls.catalogs.get(&agent).and_then(|c| c.models.iter().find(|m| m.id == model))
        else {
            return;
        };
        for setting in self.controls.behavior(&scope, row, &value) {
            value.values.insert(setting.id, setting.current);
        }
        if let Some((key, v)) = option {
            value.values.insert(key, v);
        }
        self.bots.preferences.insert((target.0, target.1, agent), value);
        cx.notify();
    }
    pub(super) fn load_bot_tools(&mut self, topic: i32, cx: &mut Context<Self>) {
        let epoch = self.controls.epoch;
        self.bots.quick = None;
        self.run(
            cx,
            |api| api.call("quick_messages_list", json!({})),
            move |s, result, cx| {
                if s.controls.epoch == epoch && s.displayed_topic() == Some(topic) {
                    s.bots.quick = Some(result);
                    cx.notify();
                }
            },
        );
    }
    fn bot_add(&self, topic: i32, cx: &Context<Self>) -> AnyElement {
        let owner = cx.weak_entity();
        let menu_owner = owner.clone();
        Button::new("bot-add")
            .ghost()
            .xsmall()
            .size_6()
            .rounded_full()
            .icon(Icon::from(IconName::Plus).size_4())
            .text_color(cx.theme().muted_foreground)
            .tooltip("添加")
            .accessibility_label("添加")
            .disabled(self.uploading || self.bots.outgoing.get(&topic).is_some_and(|o| o.pending))
            .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, w, cx| {
                let owner = owner.clone();
                let item =
                    PopupMenuItem::new("附加文件").icon(IconName::Paperclip).on_click(move |_, w, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            if s.displayed_topic() == Some(topic) {
                                s.pick_attachments(w, cx);
                            }
                        });
                    });
                let parent = menu_owner.clone();
                let create = menu_owner.clone();
                menu.min_w(px(192.))
                    .item(item)
                    .submenu_with_icon(
                        Some(Icon::from(IconName::MessageSquareText)),
                        "快捷消息",
                        w,
                        cx,
                        move |menu, _, cx| quick_choices(menu, (parent.clone(), topic), cx),
                    )
                    .submenu_with_icon(
                        Some(Icon::from(IconName::Sparkles)),
                        crate::home::builtin::title(),
                        w,
                        cx,
                        move |menu, _, _| crate::home::builtin::group_menu(menu, create.clone(), topic),
                    )
            })
            .into_any_element()
    }
    pub(super) fn group_toolbar(
        &self,
        (topic, bot, disabled): (i32, &Profile, bool),
        cx: &Context<Self>,
    ) -> Div {
        let (compact, tight) = (self.bots.compact, self.bots.tight);
        let owner = cx.weak_entity();
        let field = self.bot_input(topic);
        let bar = h_flex()
            .gap_1()
            .w_full()
            .min_w_0()
            .px_2()
            .when(tight, |v| v.px_1())
            .pb_2()
            .child(self.bot_add(topic, cx))
            .child(self.bot_selectors((topic, bot, compact), cx))
            .child(div().flex_1().min_w_0().h_0())
            .child(self.bot_send_control(topic, disabled, cx));
        let field = field.filter(|_| !self.bots.outgoing.get(&topic).is_some_and(|out| out.pending));
        let bar = bar.when_some(field, crate::composer_field::blank_toolbar);
        div().w_full().min_w_0().child(bar).on_children_prepainted(move |children, w, _| {
            let Some(row) = children.first() else { return };
            let narrow = row.size.width < w.rem_size() * COMPACT_WIDTH;
            let stacked = row.size.width < w.rem_size() * TIGHT_WIDTH;
            if (compact, tight) == (narrow, stacked) { return; }
            let owner = owner.clone();
            w.on_next_frame(move |w, cx| {
                let _ = owner.update(cx, |s, cx| {
                    if s.displayed_topic() != Some(topic) || (s.bots.compact, s.bots.tight) == (narrow, stacked) { return; }
                    s.bots.compact = narrow;
                    s.bots.tight = stacked;
                    s.update_topic_hint(topic, w, cx);
                    cx.notify();
                });
            });
        })
    }
    fn bot_send_control(&self, topic: i32, disabled: bool, cx: &Context<Self>) -> Button {
        let disabled = disabled || self.uploading || self.bots.saving || !self.bots.room.ready;
        let run = self.bots.room.runs.iter().find(|r| active(r)).and_then(|r| r["id"].as_i64());
        let action = if let Some(id) = run {
            Button::new("group-stop")
                .icon(crate::sidebar_controls::icon(include_bytes!("../assets/chat/Stop.svg"), 14.))
                .tooltip("停止本轮")
                .accessibility_label("停止本轮")
                .disabled(self.bots.room.stopping.contains(&id))
                .on_click(cx.listener(move |s, _, _, cx| s.stop_bots((topic, id), cx)))
        } else {
            Button::new("group-send")
                .icon(crate::sidebar_controls::icon(include_bytes!("../assets/chat/Send.svg"), 16.))
                .tooltip(crate::workspace_settings::shortcuts::send_hint("发送", cx))
                .accessibility_label("发送")
                .disabled(disabled)
                .when(disabled, |v| v.opacity(0.5))
                .on_click(cx.listener(move |s, _, w, cx| s.submit_bot((topic, vec![]), w, cx)))
        };
        Self::send_style(action, run.is_some(), cx)
            .when(self.bots.tight, |b| b.size(px(32.)))
    }
}
fn quick_choices(mut menu: PopupMenu, (parent, topic): (WeakEntity<Workspace>, i32), cx: &App) -> PopupMenu {
    let Some(owner) = parent.upgrade() else { return menu };
    let entries = match &owner.read(cx).bots.quick {
        Some(Ok(entries)) if entries.is_empty() => return menu.label("暂无快捷消息"),
        Some(Ok(entries)) => entries,
        Some(Err(_)) => {
            return menu.item(PopupMenuItem::new("加载失败，重试").on_click(move |_, _, cx| {
                let _ = parent.update(cx, |s, cx| s.load_bot_tools(topic, cx));
            }));
        }
        None => return menu.label("正在加载…"),
    };
    for message in entries {
        let target = parent.clone();
        let text = message.content.clone();
        menu = menu.item(PopupMenuItem::new(message.label().to_owned()).on_click(move |_, w, cx| {
            let _ = target.update(cx, |s, cx| {
                if s.displayed_topic() != Some(topic) {
                    return;
                }
                if let Some(field) = s.bot_input(topic) {
                    field.update(cx, |input, cx| {
                        input.focus(w, cx);
                        input.replace(&text, w, cx);
                    });
                }
            });
        }));
    }
    menu.scrollable(true).max_h(px(320.))
}
