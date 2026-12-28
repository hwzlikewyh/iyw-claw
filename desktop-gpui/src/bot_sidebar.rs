use super::*;
use crate::sidebar_controls::{TREE_ICON, TREE_INDENT};
use crate::sidebar_tree::Row;
use gpui_kit::{base::Button as Bare, component::tooltip::Tooltip};
impl Bots {
    pub(crate) fn sidebar_rows(&self, rows: &mut Vec<Row>) {
        if self.groups.is_empty() || self.catalog_error.is_some() {
            rows.push(Row::BotActions);
        }
        for (i, g) in self.groups.iter().enumerate() {
            rows.push(Row::BotGroup(i));
            if !self.folded.contains(&g.id) {
                rows.extend((0..g.topics.len()).map(|t| Row::BotTopic(i, t)));
            }
        }
    }
}
#[path = "bot_sidebar_actions.rs"]
mod actions;
impl Workspace {
    pub(crate) fn bot_heading(&self, heading: Bare, cx: &Context<Self>) -> AnyElement {
        h_flex()
            .group("bot-row")
            .w_full()
            .h(px(32.))
            .pr(px(6.))
            .text_color(cx.theme().muted_foreground)
            .gap_px()
            .child(heading.flex_1().min_w_0())
            .child(self.bot_action("manage-bots", ("管理 Bot", IconName::Bot), cx).justify_end()
                .on_click(cx.listener(|s, _, w, cx| s.start_bot_form(dialog::Mode::Manage, w, cx))))
            .child(self.bot_action("new-group", ("新建群聊", IconName::Plus), cx).justify_end()
                .on_click(cx.listener(|s, _, w, cx| s.start_bot_form(dialog::Mode::Group(None), w, cx))))
            .into_any_element()
    }
    pub(crate) fn bot_actions(&self, cx: &Context<Self>) -> AnyElement {
        let loading = self.bots.loading && !self.bots.checked;
        let retry = self.bots.catalog_error.is_some();
        let label = if loading {
            "正在加载 Bot 群聊..."
        } else if retry {
            "重新加载群聊"
        } else {
            "新建群聊"
        };
        let colors = crate::appearance::Colors::get(cx);
        Bare::new("bot-group-empty")
            .accessibility_label(label)
            .disabled(loading)
            .flex()
            .items_center()
            .justify_start()
            .w_full()
            .h(px(32.))
            .px_2()
            .gap_2()
            .rounded(px(10.))
            .text_color(colors.muted_fg)
            .text_xs()
            .when_some(self.bots.catalog_error.clone(), |b, error| {
                b.tooltip(move |w, cx| Tooltip::new(error.clone()).build(w, cx))
            })
            .when(!retry && !loading, |b| b.child(Icon::from(IconName::Plus).size(px(TREE_ICON))))
            .child(crate::dialog_controls::text(label))
            .hover(move |s| s.bg(colors.muted.opacity(0.55)).text_color(colors.foreground))
            .on_click(cx.listener(move |s, _, w, cx| {
                if retry {
                    s.refresh_bots(cx);
                    cx.notify();
                } else {
                    s.start_bot_form(dialog::Mode::Group(None), w, cx);
                }
            }))
            .into_any_element()
    }
    pub(crate) fn bot_group_row(&self, index: usize, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(group) = self.bots.groups.get(index) else {
            return div().into_any_element();
        };
        let id = group.id;
        let folded = self.bots.folded.contains(&id);
        let topic = self
            .bots
            .last_topic
            .filter(|t| group.topics.iter().any(|item| item.id == *t))
            .or_else(|| group.topics.first().map(|t| t.id));
        let hint = group.name.clone();
        let active = folded && topic.is_some() && self.displayed_topic() == topic;
        let arrow = crate::sidebar_controls::fold_arrow((("bot-fold", id as usize).into(), folded), w, cx);
        let foreground = cx.theme().foreground;
        let accent = cx.theme().accent;
        h_flex()
            .group("bot-row")
            .w_full()
            .h(px(32.))
            .min_w_0()
            .pr_1()
            .rounded(px(10.))
            .when(active, |v| v.bg(accent))
            .hover(move |v| v.bg(accent.opacity(0.6)))
            .child(
                Bare::new(("fold-bot-group", id as usize))
                    .size(px(TREE_INDENT))
                    .flex_shrink_0()
                    .accessibility_label(format!("{}{}", if folded { "展开" } else { "收起" }, group.name))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(cx.theme().muted_foreground)
                    .aria_expanded(!folded)
                    .rounded(px(8.))
                    .hover(move |b| b.text_color(foreground))
                    .child(arrow)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if !s.bots.folded.remove(&id) {
                            s.bots.folded.insert(id);
                        }
                        s.rebuild_tree();
                        cx.notify();
                    })),
            )
            .child(
                Bare::new(("bot-group", id as usize))
                    .flex()
                    .items_center()
                    .justify_start()
                    .h_full()
                    .gap(px(8.))
                    .flex_1()
                    .min_w_0()
                    .accessibility_label(group.name.clone())
                    .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
                    .child(
                        Icon::from(IconName::UsersRound)
                            .size(px(TREE_ICON))
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(rems(0.8125))
                            .font_weight(FontWeight::MEDIUM)
                            .child(group.name.clone()),
                    )
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if let Some(t) = topic {
                            s.open_bot_topic(t, w, cx);
                        } else {
                            s.bot_dialog(dialog::Mode::Topic(id), w, cx);
                        }
                    })),
            )
            .child(self.bot_action(("bot-add-topic", id as usize), ("新建话题", IconName::Plus), cx).on_click(
                cx.listener(move |s, _, w, cx| {
                    if let Some(t) = topic {
                        s.open_bot_topic(t, w, cx);
                    }
                    s.bot_dialog(dialog::Mode::Topic(id), w, cx);
                }),
            ))
            .child(self.bot_item_menu(("group", id), &group.name, cx))
            .into_any_element()
    }
    pub(crate) fn bot_topic_row(&self, (i, j): (usize, usize), cx: &Context<Self>) -> AnyElement {
        let Some(topic) = self.bots.groups.get(i).and_then(|g| g.topics.get(j)) else {
            return div().into_any_element();
        };
        let id = topic.id;
        let hint = topic.title.clone();
        let active = self.displayed_topic() == Some(id);
        let accent = cx.theme().accent;
        h_flex().w_full().h_8().min_w_0().pr_1().rounded(px(10.)).group("bot-row")
            .hover(move |v| v.bg(accent.opacity(0.6)))
            .child(Bare::new(("bot-topic", id as usize)).flex_1().min_w_0()
            .accessibility_label(topic.title.clone())
            .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
            .selected(active)
            .relative()
            .flex()
            .items_center()
            .justify_start()
            .gap(px(8.))
            .h(px(32.))
            .w_full()
            .pl(px(TREE_INDENT))
            .pr_2()
            .rounded(px(10.))
            .text_size(rems(0.8125))
            .hover(move |v| v.bg(accent.opacity(0.6)))
            .when(active, |b| b.bg(accent).font_weight(FontWeight::MEDIUM))
            .child(
                div()
                    .absolute()
                    .left(px(TREE_INDENT / 2.))
                    .top_0()
                    .bottom_0()
                    .w(px(1.))
                    .bg(cx.theme().border),
            )
            .child(Icon::from(IconName::Hash).size(px(TREE_ICON)).text_color(cx.theme().muted_foreground))
            .child(div().min_w_0().truncate().child(topic.title.clone()))
            .on_click(cx.listener(move |s, _, w, cx| s.open_bot_topic(id, w, cx))))
            .child(self.bot_item_menu(("topic", id), &topic.title, cx))
            .into_any_element()
    }
    pub(super) fn open_bot_page(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let topic = self
            .bots
            .last_topic
            .filter(|id| self.bots.group(*id).is_some())
            .or_else(|| self.bots.groups.iter().find_map(|g| g.topics.first()).map(|t| t.id));
        if let Some(id) = topic {
            return self.open_bot_topic(id, w, cx);
        }
        self.file_task.take();
        self.preview.take();
        self.page_request.take();
        self.page_view = Some(("Bot 群聊".into(), Page::Bot(None)));
        cx.notify();
    }
    pub(crate) fn bot_rail(&self, cx: &Context<Self>) -> AnyElement {
        let colors = crate::appearance::Colors::get(cx);
        colors
            .nav("bot-rail", "Bot 群聊", (Icon::from(IconName::UsersRound).size(px(TREE_ICON)), true, false))
            .tab_stop(self.home.collapsed)
            .when(self.bot_page_visible(), |b| b.bg(colors.primary.opacity(0.08)).text_color(colors.primary))
            .on_click(cx.listener(|s, _, w, cx| s.open_bot_page(w, cx)))
            .into_any_element()
    }
    pub(crate) fn bot_empty(&self, cx: &Context<Self>) -> AnyElement {
        let mut view = v_flex().size_full().justify_center().items_center().gap_3().px_6();
        if self.bots.loading {
            return view.child("正在加载 Bot 群聊...").into_any_element();
        }
        if let Some(error) = self.bots.catalog_error.as_ref().or(self.bots.error.as_ref()) {
            view = view
                .child(
                    div()
                        .text_sm()
                        .text_color(crate::appearance::Colors::get(cx).danger())
                        .child(error.clone()),
                )
                .child(self.bot_actions(cx));
        }
        view.child(Icon::from(IconName::UsersRound).size_8().text_color(cx.theme().muted_foreground))
            .child(div().font_weight(FontWeight::MEDIUM).child("Bot 群聊"))
            .child(
                div()
                    .text_sm()
                    .max_w(rems(21.))
                    .text_center()
                    .text_color(cx.theme().muted_foreground)
                    .child("创建 Bot，选择工作文件夹和群成员，开始第一个话题。"),
            )
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .justify_center()
                    .child(
                        Button::new("empty-new-bot")
                            .outline()
                            .icon(IconName::Bot)
                            .label("新建 Bot")
                            .on_click(
                                cx.listener(|s, _, w, cx| s.bot_dialog(dialog::Mode::Profile(None), w, cx)),
                            ),
                    )
                    .child(
                        Button::new("empty-new-group")
                            .primary()
                            .icon(IconName::Plus)
                            .label("新建群聊")
                            .on_click(
                                cx.listener(|s, _, w, cx| s.bot_dialog(dialog::Mode::Group(None), w, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }
}
