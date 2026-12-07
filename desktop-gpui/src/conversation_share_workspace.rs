use super::*;
use crate::appearance::Colors;
use gpui_kit::{
    assets::IconName,
    component::{checkbox::Checkbox, h_flex, Disableable, Icon},
    prelude::FluentBuilder,
};

impl Workspace {
    pub(crate) fn share_trigger(&self, cx: &Context<Self>) -> impl IntoElement {
        let busy = self
            .conversation_share
            .as_ref()
            .is_some_and(|view| view.read(cx).busy());
        Button::new("share-conversation")
            .ghost()
            .size(rems(2.))
            .rounded_full()
            .p_0()
            .child(Icon::from(IconName::Share2).size(rems(1.)))
            .accessibility_label("分享会话")
            .tooltip("分享会话")
            .disabled(busy)
            .on_click(cx.listener(|s, _, w, cx| s.toggle_conversation_share(w, cx)))
    }
    fn toggle_conversation_share(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.conversation_share.is_some() {
            self.close_conversation_share(cx);
            return;
        }
        let Some(conversation) = self.selected.as_ref().filter(|v| v.id > 0) else {
            return;
        };
        let Some(api) = self.api.clone() else {
            return;
        };
        let input = (api, conversation.id, conversation.agent_type.clone());
        let owner = cx.weak_entity();
        let share = cx.new(|cx| {
            let mut s = Share::new(owner);
            s.load(input, w, cx);
            s
        });
        self.conversation_share = Some(share);
        self.history
            .layout
            .remeasure_items(0..self.history.len() + 2);
        cx.notify();
    }
    pub(crate) fn close_conversation_share(&mut self, cx: &mut Context<Self>) {
        if self
            .conversation_share
            .as_ref()
            .is_some_and(|view| view.read(cx).busy())
        {
            return;
        }
        self.conversation_share = None;
        self.show_web_layers(self.dialog_count == 0, cx);
        self.history
            .layout
            .remeasure_items(0..self.history.len() + 2);
        cx.notify();
    }
    pub(crate) fn share_expanded(&self, cx: &App) -> bool {
        self.page_view.is_none()
            && self
                .conversation_share
                .as_ref()
                .is_some_and(|v| v.read(cx).expanded)
    }
    pub(crate) fn sharing_row(
        &self,
        (ids, role): (Vec<String>, &str),
        row: AnyElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(share) = &self.conversation_share else {
            return row;
        };
        let state = share.read(cx);
        if state.expanded || role == "system" {
            return row;
        }
        let eligible: Vec<_> = ids
            .into_iter()
            .filter(|id| state.selection.available.contains(id))
            .collect();
        let count = eligible
            .iter()
            .filter(|id| state.selection.selected.contains(*id))
            .count();
        let disabled = eligible.is_empty() || state.busy() || state.selection.result;
        let target = share.downgrade();
        let c = Colors::get(cx);
        h_flex()
            .w_full()
            .min_w_0()
            .items_start()
            .gap_3()
            .child(
                Checkbox::new("share-message-selected")
                    .mt_3()
                    .flex_shrink_0()
                    .checked(count > 0 && count == eligible.len())
                    .indeterminate(count > 0 && count < eligible.len())
                    .disabled(disabled)
                    .accessibility_label(if role == "user" {
                        "选择分享提问"
                    } else {
                        "选择分享回答"
                    })
                    .on_click(move |checked, _, cx| {
                        if let Some(share) = target.upgrade() {
                            share.read(cx).toggle(&eligible, *checked, cx);
                        }
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .rounded(rems(0.875))
                    .when(count > 0, |v| v.bg(c.primary.opacity(0.05)))
                    .child(row),
            )
            .into_any_element()
    }
    pub(crate) fn share_footer(&self, w: &Window, cx: &App) -> Option<AnyElement> {
        let share = self.conversation_share.as_ref()?;
        let state = share.read(cx);
        if state.expanded {
            return None;
        }
        Some(
            div()
                .h(px(state.height.min(
                    f32::from(w.viewport_size().height) * FOOTER_FRACTION,
                )))
                .w_full()
                .flex_shrink_0()
                .child(share.clone())
                .into_any_element(),
        )
    }
    pub(crate) fn share_overlay(&self, cx: &App) -> Option<AnyElement> {
        if !self.share_expanded(cx) {
            return None;
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .child(self.conversation_share.clone()?)
                .into_any_element(),
        )
    }
}
