use super::*;
use gpui_kit::component::input::InputEvent;
const TOPIC_HINT: &str = "发送群消息，输入 @ 提及成员";
impl Workspace {
    pub(super) fn update_topic_hint(&self, topic: i32, w: &mut Window, cx: &mut App) {
        let hint = if self.bots.tight { "发送群消息" } else { TOPIC_HINT };
        if let Some(input) = self.bots.inputs.get(&topic) {
            input.update(cx, |f, cx| f.set_placeholder(hint, w, cx));
        }
    }

    fn header_actions(&self, group: &Group, (topic, compact): (i32, bool), cx: &Context<Self>) -> Div {
        let id = group.id;
        let action = |key: &'static str, (label, icon, mode): (&'static str, IconName, dialog::Mode)| {
            Button::new(key)
                .small()
                .ghost()
                .size_8()
                .when(compact, |b| b.size(px(30.)))
                .rounded_full()
                .icon(Icon::from(icon).size_4())
                .accessibility_label(label)
                .tooltip(label)
                .on_click(cx.listener(move |s, _, w, cx| s.bot_dialog(mode, w, cx)))
        };
        h_flex()
            .ml_auto()
            .max_w_full()
            .flex_shrink_0()
            .flex_wrap()
            .gap_2()
            .when(compact, |v| v.gap(px(3.)))
            .child(action("topic-memory", ("话题记忆", IconName::Brain, dialog::Mode::Memory(topic))))
            .child(self.group_menu(group, (topic, compact), cx))
            .child(action("new-topic", ("新建话题", IconName::MessageSquarePlus, dialog::Mode::Topic(id))))
            .child(action("group-settings", ("群组设置", IconName::Settings2, dialog::Mode::Group(Some(id)))))
    }

    pub(crate) fn open_bot_topic(&mut self, topic: i32, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.pending {
            return;
        }
        self.close_sidebar_drawer(w, cx);
        self.file_task.take();
        self.preview.take();
        self.page_request.take();
        self.bots.error = None;
        if let Some(group) = self.bots.group(topic).map(|g| g.id) {
            self.bots.folded.remove(&group);
        }
        self.tree.folded.remove(&crate::sidebar_tree::Section::Bots);
        self.bots.last_topic = Some(topic);
        self.rebuild_tree();
        let input = self
            .bots
            .inputs
            .entry(topic)
            .or_insert_with(|| {
                let field = cx.new(|cx| {
                    TextareaState::new(w, cx)
                        .auto_grow(1, 9)
                        .submit_on_enter(true)
                });
                cx.subscribe_in(&field, w, move |s, input, event: &InputEvent, w, cx| {
                    if s.displayed_topic() != Some(topic) {
                        return;
                    }
                    if matches!(event, InputEvent::Change) {
                        s.bots.suggest = Some(0);
                        s.bots.suggestion_scroll.set_offset(Point::default());
                        cx.notify();
                    }
                    if matches!(event, InputEvent::Focus | InputEvent::Blur) {
                        cx.notify();
                    }
                    if matches!(event, InputEvent::PressEnter { secondary: false, shift: false })
                        && !input.read(cx).is_composing()
                        && crate::workspace_settings::shortcuts::send_key(cx) == "enter"
                    {
                        if !s.choose_suggestion(None, w, cx) {
                            s.submit_bot((topic, vec![]), w, cx);
                        }
                    }
                })
                .detach();
                field
            })
            .clone();
        self.page_view = Some(("Bot 群聊".into(), Page::Bot(Some(topic))));
        self.update_topic_hint(topic, w, cx);
        input.update(cx, |f, cx| f.focus(w, cx));
        cx.notify();
    }
    pub(crate) fn bot_topic(&self, topic: i32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(group) = self.bots.group(topic) else {
            return v_flex()
                .size_full()
                .justify_center()
                .items_center()
                .child(if self.bots.loading { "正在加载 Bot 群聊…" } else { "未找到话题" })
                .child(self.bot_activity(&self.bots.room, cx))
                .child(
                    Button::new("reload-topic")
                        .ghost()
                        .label("刷新")
                        .on_click(cx.listener(|s, _, _, cx| s.refresh_bots(cx))),
                )
                .into_any_element();
        };
        let Some(input) = self.bots.inputs.get(&topic) else {
            return div().into_any_element();
        };
        let thread = &self.bots.room;
        let composer = v_flex()
            .w_full()
            .max_w(rems(56.))
            .min_w_0()
            .pb_2()
            .px_4()
            .child(self.bot_pending(window, cx))
            .child(self.bot_activity(thread, cx))
            .child(self.group_composer((group, topic, input), window, cx));
        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .items_center()
            .child(self.bot_header(group, (topic, window.viewport_size().width < px(640.)), cx))
            .child(self.bot_log(thread, cx))
            .child(composer)
            .into_any_element()
    }
    fn bot_header(&self, group: &Group, (topic, narrow): (i32, bool), cx: &Context<Self>) -> Div {
        let compact = narrow || self.bots.compact;
        h_flex()
            .w_full()
            .min_w_0()
            .min_h(rems(3.))
            .flex_shrink_0()
            .flex_wrap()
            .gap_x_2()
            .gap_y_1()
            .px_5()
            .py_1p5()
            .when(compact, |v| v.px(px(8.)))
            .border_b_1()
            .border_color(cx.theme().border)
            .child(topic_title(group, (topic, self.bots.tight), cx))
            .child(self.header_actions(group, (topic, compact), cx))
    }
    pub(crate) fn bot_agent(&self, bot: &Profile) -> String {
        self.agents.iter().find(|a| a.agent_type == bot.agent_type).map_or_else(
            || crate::session_manager::builtin_name(&bot.agent_type).unwrap_or("不可用").to_owned(),
            |a| a.name.clone(),
        )
    }
    fn bot_log(&self, thread: &Thread, cx: &Context<Self>) -> AnyElement {
        if thread.messages.is_empty() {
            return v_flex()
                .flex_1()
                .justify_center()
                .text_sm()
                .gap_2()
                .items_center()
                .text_color(cx.theme().muted_foreground)
                .when(thread.loading, |v| v.child("正在加载 Bot 群聊..."))
                .when(!thread.loading && thread.error.is_none(), |v| {
                    v.child(Icon::from(IconName::UsersRound).size_7().mb_1())
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().foreground)
                                .child("此话题暂无消息"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_center()
                                .child("输入 @成员 指定回复人，或用 @所有人 邀请全体成员。"),
                        )
                })
                .into_any_element();
        }
        let owner = cx.weak_entity();
        let topic = thread.topic;
        let layout = thread.layout.clone().expect("loaded topic layout");
        list(layout, move |i, w, cx| {
            let Some(s) = owner.upgrade() else {
                return div().into_any_element();
            };
            let bots = &s.read(cx).bots;
            let room = &bots.room;
            if room.topic != topic {
                return div().into_any_element();
            }
            let Some(message) = room.messages.get(i).cloned() else {
                return div().into_any_element();
            };
            let outcome = Some(v_flex().gap_1().children(message.outcome(room,cx)).child(message.actions(bots, owner.clone())));
            let avatar = message.bot_id.and_then(|id| bots.profiles.iter().find(|p| p.id == id)?.avatar).or(message.bot_avatar);
            let last = i + 1 == room.messages.len();
            message.topic_row((outcome, last, avatar, owner.clone()), w, cx)
        })
        .flex_1()
        .min_h_0()
        .w_full()
        .max_w(rems(56.))
        .px_4()
        .into_any_element()
    }
}

impl Workspace {
    pub(crate) fn locate_bot_topic(&mut self, topic: i32, cx: &mut Context<Self>) {
        use crate::sidebar_tree::{Row, Section};
        let Some(group) = self.bots.group(topic).map(|g| g.id) else { return };
        self.tree.folded.remove(&Section::Bots);
        self.bots.folded.remove(&group);
        self.rebuild_tree();
        let index = self.tree.rows.iter().position(|row| match *row {
            Row::BotTopic(i, j) => self.bots.groups[i].topics[j].id == topic,
            _ => false,
        });
        if let Some(i) = index {
            self.tree.scroll.scroll_to_item(i, ScrollStrategy::Center);
        }
        cx.notify();
    }
}

fn topic_title(group: &Group, (topic, tight): (i32, bool), cx: &App) -> Div {
    let title = group.topics.iter().find(|t| t.id == topic).map_or("", |t| t.title.as_str());
    let muted = cx.theme().muted_foreground;
    let group_hint = group.name.clone();
    let title_hint = title.to_owned();
    h_flex()
        .flex_1()
        .min_w(rems(7.5))
        .max_w_full()
        .gap_2()
        .text_sm()
        .when(!tight, |v| v.child(Icon::from(IconName::UsersRound).size_4().text_color(muted)))
        .child(
            div()
                .id("bot-group-name")
                .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(group_hint.clone()).build(w, cx))
                .max_w(relative(0.48))
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(group.name.clone()),
        )
        .child(Icon::from(IconName::Hash).size(rems(0.875)).text_color(muted))
        .child(
            div().id("bot-topic-title").min_w_0().truncate().child(title.to_owned())
                .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(title_hint.clone()).build(w, cx)),
        )
}
