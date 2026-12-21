use super::*;
use crate::{model_picker::Member as Recipient, selector_data::Setting};
impl Workspace {
    pub(super) fn bot_picker_active(&self, target: Recipient) -> bool {
        self.displayed_topic() == Some(target.0)
            || self.page_view.is_none()
                && self.chat_recipient().is_some_and(|(topic, bot)| (topic, bot.id) == target)
    }
    pub(crate) fn bot_selectors(
        &self,
        (topic, bot, compact): (i32, &Profile, bool),
        cx: &Context<Self>,
    ) -> AnyElement {
        let scope = (bot.agent_type.clone(), None);
        let target = (topic, bot.id);
        if compact {
            self.member_options(topic, bot, cx)
        } else {
            let choice = self.bot_selection(topic, bot);
            let settings = self.controls.settings(&scope, &choice);
            let mut row = h_flex().min_w_0().gap_1().flex_wrap();
            for entry in settings.iter().filter(|s| s.id == "mode") {
                row = row.child(self.member_setting((target, bot), entry.clone(), cx));
            }
            row = row.child(self.member_model_selector((scope, Some(target)), cx));
            for entry in settings.into_iter().filter(|s| s.id == "collaboration_mode") {
                row = row.child(self.member_setting((target, bot), entry, cx));
            }
            row.into_any_element()
        }
    }
    fn member_setting(
        &self,
        (target, bot): (Recipient, &Profile),
        setting: Setting,
        cx: &Context<Self>,
    ) -> AnyElement {
        let owner = cx.weak_entity();
        let agent = bot.agent_type.clone();
        crate::selector_ui::setting_button(setting, (false, cx), move |key, id, cx| {
            let _ = owner.update(cx, |s, cx| {
                if !s.bot_picker_active(target) {
                    return;
                }
                let Some(bot) = s.member_for_picker(target, &agent) else { return };
                let mut choice = s.bot_selection(target.0, bot);
                if key == "mode" {
                    choice.mode = Some(id.to_owned());
                } else {
                    choice.values.insert(key.to_owned(), id.to_owned());
                }
                s.bots.preferences.insert((target.0, target.1, agent.clone()), choice);
                cx.notify();
            });
        })
        .into_any_element()
    }
    fn member_options(&self, topic: i32, bot: &Profile, cx: &Context<Self>) -> AnyElement {
        let bot = bot.clone();
        Button::new("bot-options")
            .ghost()
            .size_6()
            .rounded_full()
            .icon(Icon::from(IconName::Cog).size_3())
            .accessibility_label("智能体设置")
            .tooltip("智能体设置")
            .on_click(cx.listener(move |s, _, w, cx| s.bot_options((topic, bot.clone()), w, cx)))
            .into_any_element()
    }
}
