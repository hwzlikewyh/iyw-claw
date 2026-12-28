use crate::{appearance::Colors, message_image::PictureHost};
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{h_flex, notification::Notification, tooltip::Tooltip, Icon, WindowExt},
    prelude::FluentBuilder,
    *,
};
use serde_json::{json, Value};
use std::time::Duration;

pub(crate) struct Actions {
    source: String,
    images: Vec<String>,
    text: Option<String>,
    agent: String,
    host: PictureHost,
    edit: Option<crate::footer_fork::EditTarget>,
    copied: bool,
    saving: bool,
}

impl Actions {
    pub(crate) fn new(
        (source, images): (String, Vec<String>),
        (agent, host): (String, PictureHost),
        edit: Option<crate::footer_fork::EditTarget>,
    ) -> Self {
        Self {
            source,
            images,
            text: None,
            agent,
            host,
            edit,
            copied: false,
            saving: false,
        }
    }

    fn text(&mut self) -> String {
        self.text
            .get_or_insert_with(|| crate::user_message_copy::display_text(&self.source))
            .clone()
    }

    fn button(
        &self,
        (key, label, icon): (&'static str, &'static str, IconName),
        cx: &App,
    ) -> Button {
        let colors = Colors::get(cx);
        let show_hint = self.host.workspace.upgrade().is_none_or(|owner| owner.read(cx).dialog_count == 0);
        Button::new(key)
            .accessibility_label(label)
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .size(px(24.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_color(colors.foreground)
            .opacity(0.)
            .group_hover("user-message", |s| s.opacity(1.))
            .focus_visible(|s| s.opacity(1.))
            .hover(move |s| s.bg(colors.muted))
            .when(show_hint, |button| button.tooltip(move |w, cx| Tooltip::new(label).build(w, cx)))
            .styles(|s| s.disabled(|s| s.opacity(0.5)))
            .child(Icon::from(icon).size(px(12.)))
    }

    fn copy(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.copied {
            return;
        }
        let mut parts = vec![self.text()];
        parts.extend(self.images.clone());
        let value = parts
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if value.trim().is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(value));
        self.copied = true;
        cx.notify();
        cx.spawn_in(w, async move |owner, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = owner.update(cx, |s, cx| {
                s.copied = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn remember(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let content = self.text();
        if content.trim().is_empty() {
            return;
        }
        let Some(api) = self.host.api.clone() else {
            return;
        };
        let agent = self.agent.clone();
        self.saving = true;
        cx.notify();
        let view = cx.weak_entity();
        w.spawn(cx, async move |cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Value>(
                        "append_user_memory_direct",
                        json!({"request":{
                            "content":content,"agentType":agent
                        }}),
                    )
                })
                .await;
            let _ = cx.update(|w, cx| {
                let _ = view.update(cx, |s, cx| {
                    s.saving = false;
                    cx.notify();
                });
                let notice = match result {
                    Ok(value) => Notification::success(if value["appended"] == true {
                        "已写入用户记忆"
                    } else {
                        "这条内容已经在用户记忆中"
                    }),
                    Err(error) => Notification::error(format!("用户记忆保存失败：{error}")),
                };
                w.push_notification(notice, cx);
            });
        })
        .detach();
    }

    fn edit_button(&self, cx: &Context<Self>) -> Option<Button> {
        let target = self.edit.as_ref()?;
        let owner = self.host.workspace.upgrade()?;
        let workspace = owner.read(cx);
        if !workspace.side_eligible() {
            return None;
        }
        let reason = workspace.edit_blocked(target);
        let button = self
            .button(
                (
                    "edit-user-message",
                    reason.unwrap_or("编辑重发"),
                    IconName::Pencil,
                ),
                cx,
            )
            .accessibility_label("编辑重发");
        Some(button.on_click(cx.listener(|s, _, w, cx| {
            let Some(target) = s.edit.clone() else { return };
            let _ = s.host.workspace.update(cx, |work, cx| {
                work.edit_sent_message((target, s.source.clone()), w, cx);
            });
            cx.notify();
        })))
    }
}

impl Render for Actions {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let copy = if self.copied {
            ("已复制", IconName::Check)
        } else {
            ("复制", IconName::Copy)
        };
        h_flex()
            .flex_shrink_0()
            .gap_1()
            .child(
                self.button(("copy-user-message", copy.0, copy.1), cx)
                    .disabled(self.source.trim().is_empty() && self.images.is_empty())
                    .on_click(cx.listener(|s, _, w, cx| s.copy(w, cx))),
            )
            .child(
                self.button(
                    (
                        "remember-user-message",
                        "记住这条消息",
                        if self.saving {
                            IconName::LoaderCircle
                        } else {
                            IconName::Brain
                        },
                    ),
                    cx,
                )
                .disabled(self.saving || self.source.trim().is_empty() || self.host.api.is_none())
                .on_click(cx.listener(|s, _, w, cx| s.remember(w, cx))),
            )
            .children(self.edit_button(cx))
    }
}
