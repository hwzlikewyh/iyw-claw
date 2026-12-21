use super::*;
use gpui_kit::{assets::IconName, component::Icon};
impl Candidate {
    pub(super) fn option_content(&self, button: Button, selected: bool, cx: &App) -> Button {
        let theme = cx.theme();
        let knowledge = matches!(self, Self::Knowledge);
        let detail = match self {
            Self::Artifact(choice) => choice.conversation.as_deref().unwrap_or_default(),
            Self::File(path, _) => path,
            Self::Link { detail, .. } | Self::Bot(_, detail) => detail,
            _ => "",
        };
        let label = self.label().to_owned();
        let hint = if detail.is_empty() { label.clone() } else { format!("{label} · {detail}") };
        let accent = theme.accent;
        button
            .role(Role::ListBoxOption)
            .h(rems(if knowledge { KNOWLEDGE_HEIGHT } else { OPTION_HEIGHT }))
            .gap_2()
            .justify_start()
            .text_left()
            .line_height(rems(1.25))
            .when(selected && !knowledge, |b| b.bg(accent).text_color(theme.accent_foreground))
            .child(self.option_icon(cx))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .when(!detail.is_empty(), |b| {
                b.child(
                    div()
                        .max_w(rems(10.))
                        .flex_shrink_0()
                        .truncate()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(detail.to_owned()),
                )
            })
            .when(knowledge, |b| {
                b.hover(move |s| s.bg(accent)).child(Icon::from(IconName::ChevronRight).size(rems(0.875)))
            })
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
    }

    fn option_icon(&self, cx: &App) -> AnyElement {
        let size = rems(0.875);
        let name = match self {
            Self::Bot(Some(bot), _) => {
                return crate::bot_groups::avatar::badge(bot.avatar, false, cx).into_any_element()
            }
            Self::Bot(None, _) => IconName::Bot,
            Self::Link { agent, uri, .. } => {
                if let Some(image) = crate::agent_glyph::image(agent) {
                    return img(image).size(size).flex_shrink_0().into_any_element();
                }
                if uri.starts_with("iyw-claw://session/") {
                    IconName::Hash
                } else {
                    IconName::Bot
                }
            }
            Self::Knowledge => return Icon::from(IconName::BookOpenText).size(rems(1.)).into_any_element(),
            Self::File(_, true) => IconName::Folder,
            Self::Artifact(choice) if choice.directory => IconName::Folder,
            _ => crate::attachment_badge::file_icon(self.label()),
        };
        Icon::from(name).size(size).flex_shrink_0().into_any_element()
    }
}
