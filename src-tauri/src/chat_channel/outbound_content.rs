use std::borrow::Cow;

use super::error::ChatChannelError;
use super::types::{InteractiveMessage, RichMessage};
use crate::user_memory::visible_text;

fn clean(value: &mut String) {
    if let Cow::Owned(visible) = visible_text(value) {
        *value = visible;
    }
}

impl RichMessage {
    pub(crate) fn remove_internal_comments(&mut self) {
        clean(&mut self.body);
        if let Some(title) = &mut self.title {
            clean(title);
            if title.trim().is_empty() {
                self.title = None;
            }
        }
        self.fields.retain_mut(|(label, value)| {
            clean(label);
            clean(value);
            !label.trim().is_empty() || !value.trim().is_empty()
        });
    }

    pub(super) fn for_delivery(mut self) -> Result<Self, ChatChannelError> {
        self.remove_internal_comments();
        if self.is_silent() {
            return Err(ChatChannelError::ConfigurationInvalid(
                "EMPTY_MESSAGE".into(),
            ));
        }
        Ok(self)
    }
}

impl InteractiveMessage {
    pub(super) fn remove_internal_comments(&mut self) {
        self.base.remove_internal_comments();
        self.buttons.retain_mut(|button| {
            clean(&mut button.label);
            !button.label.trim().is_empty()
        });
    }
}
