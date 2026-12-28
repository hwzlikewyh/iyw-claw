use crate::{transcript::History, workspace::Workspace};
use gpui_kit::{
    component::{button::Button, button::ButtonVariants, v_flex},
    prelude::FluentBuilder,
    *,
};

const ROW_GAP: f32 = 16.;
const COLUMN_WIDTH: f32 = 866.;

impl Workspace {
    pub(super) fn message_list(&self, w: &Window, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let state = self.history.layout.clone();
        let observer = owner.clone();
        state.set_scroll_handler(move |event, _, cx| {
            let _ = observer.update(cx, |s, cx| {
                s.history.navigation.generation = s.history.navigation.generation.wrapping_add(1);
                let changed = s
                    .history
                    .navigation
                    .update_current(event.visible_range.start, event.is_following_tail);
                if changed || s.reading_history == event.is_following_tail {
                    s.reading_history = !event.is_following_tail;
                    s.schedule_history_reclaim(cx);
                    cx.notify();
                }
            });
        });
        let narrow = f32::from(state.viewport_bounds().size.width) <= 930.;
        let list = list(state, move |index, w, cx| {
            let Some(owner) = owner.upgrade() else {
                return div().into_any_element();
            };
            if index == 0 {
                return history_button(&owner, cx);
            }
            owner.update(cx, |workspace, cx| {
                let host = crate::message_image::PictureHost {
                    workspace: cx.weak_entity(),
                    reading: workspace.reading_history,
                    api: workspace.api.clone(),
                    gallery: Default::default(),
                };
                let (key, content) = if index <= workspace.history.len() {
                    let agent = workspace
                        .selected
                        .as_ref()
                        .map_or(workspace.agent.as_str(), |chat| &chat.agent_type);
                    let (key, turn) = workspace.history.row(index - 1);
                    let label = match turn.role() {
                        "user" => "用户消息",
                        "system" => "系统通知",
                        _ => "助手回复",
                    };
                    let row = turn
                        .render((agent, &host), w, cx)
                        .id(("turn", index))
                        .role(Role::Article)
                        .aria_label(label);
                    let row = if turn.role() == "assistant" {
                        let target = (cx.weak_entity(), index - 1);
                        v_flex()
                            .w_full()
                            .min_w_0()
                            .child(row)
                            .child(turn.completion_notice(workspace, cx.weak_entity(), cx))
                            .child(workspace.reply_artifact_cards(turn.artifact_references(), w, cx))
                            .child(turn.footer(workspace, target, w, cx))
                            .into_any_element()
                    } else {
                        row.into_any_element()
                    };
                    let row = if workspace.conversation_share.is_some() {
                        workspace.sharing_row((turn.share_ids(), turn.role()), row, cx)
                    } else {
                        row
                    };
                    (key.to_owned(), row)
                } else {
                    (
                        "live".to_owned(),
                        workspace.live_tail(&host, w, cx).into_any_element(),
                    )
                };
                let content = workspace.before_turn(index, content, cx);
                let mut frame = div();
                if narrow {
                    frame = frame.pl(rems(3.));
                }
                frame
                    .id(SharedString::from(key))
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .w_full()
                            .max_w(rems(COLUMN_WIDTH / 16.))
                            .px_4()
                            .pb(rems(ROW_GAP / 16.))
                            .child(content),
                    )
                    .into_any_element()
            })
        })
        .flex_1()
        .min_h_0()
        .w_full();
        let mut area = div()
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(list);
        if !self.has_bot_history() && self.history.confirmed_empty
            && self.history.is_empty()
            && self.tail.is_empty()
            && !self.pending
            && !self.busy
            && !self.streaming
            && !self.cards.waiting()
        {
            let label = crate::native_language::label(
                "Folder",
                &["chat", "messageList", "emptyConversation"],
            )
            .unwrap_or("当前会话暂无消息。");
            area = area.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(rems(3.))
                    .px_4()
                    .text_center()
                    .text_sm()
                    .text_color(crate::appearance::Colors::get(cx).muted_fg)
                    .child(label),
            );
        }
        area = area
            .child(self.message_navigation(w, cx))
            .child(self.conversation_tool_chips(cx));
        if self.reading_history && !self.streaming {
            let control = Button::new("return-latest")
                .outline()
                .size_8()
                .p_0()
                .rounded_full()
                .accessibility_label("查看最新回复")
                .tooltip("查看最新回复")
                .icon(gpui_kit::component::IconName::ArrowDown)
                .on_click(cx.listener(|s, _, _, cx| {
                    s.history.layout.set_follow_mode(FollowMode::Tail);
                    s.reading_history = false;
                    s.schedule_history_reclaim(cx);
                    cx.notify();
                }));
            area = area.child(
                div()
                    .absolute()
                    .bottom_3()
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(control),
            );
        }
        area
    }

    fn live_tail(
        &self,
        host: &crate::message_image::PictureHost,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut live = v_flex().gap_3();
        let agent = self
            .selected
            .as_ref()
            .map_or(self.agent.as_str(), |chat| &chat.agent_type);
        if let Some((_, turn)) = self.history.pending_row() {
            live = live.child(
                turn.render((agent, host), w, cx)
                    .id("pending-user-message")
                    .role(Role::Article)
                    .aria_label("本轮发送的消息"),
            );
        }
        if self.draw_activity_border {
            live = live.child(crate::working_mark::header(
                (agent, &self.composer_activity),
                w,
                cx,
            ));
        } else if !self.tail.is_empty() && !self.streaming {
            live = live.child(crate::working_mark::identity(agent, cx));
        }
        if !self.streaming && !self.pending && !self.busy && self.tail.is_empty() {
            if let Some(outcome) = self.history.unrendered_outcome() {
                live = live.child(crate::working_mark::identity(agent, cx)).child(
                    crate::turn_completion::notice(
                        outcome,
                        Some((host.workspace.clone(), self.epoch, self.cards.waiting())),
                        cx,
                    ),
                );
            }
        }
        let live = live.child(self.tail.render((self.streaming, host), w, cx));
        if let Some(message) = self.tail.message_id() {
            live.child(
                self.reply_artifact_cards(
                    &crate::reply_artifacts::Registration::message(message),
                    w, cx,
                ),
            )
        } else {
            live
        }
    }
}

fn history_button(owner: &Entity<Workspace>, cx: &App) -> AnyElement {
    let container = div().w_full().pt(px(ROW_GAP)).flex().justify_center();
    if owner.read(cx).before == 0 {
        return container.into_any_element();
    }
    let view = owner.downgrade();
    let loading = owner.read(cx).older_pending;
    container
        .child(
            Button::new("previous")
                .ghost()
                .h_8().px_3().rounded_full().text_sm()
                .loading(loading)
                .when(!loading, |v| v.icon(crate::sidebar_controls::icon(
                    include_bytes!("../assets/dialog/ChevronRight.svg"), 14.,
                ).transform(Transformation::rotate(percentage(0.75)))))
                .label(if loading { "正在加载…" } else { "加载更早的消息" })
                .accessibility_label("加载更早的消息")
                .on_click(move |_, _, cx| {
                    let _ = view.update(cx, |s, cx| s.load_history(true, cx));
                }),
        )
        .into_any_element()
}

impl History {
    pub(super) fn tail_changed(&self) {
        let tail = self.len() + 1;
        self.layout.remeasure_items(tail..tail + 1);
    }
}
