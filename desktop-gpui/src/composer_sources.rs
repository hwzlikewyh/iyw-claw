use crate::{
    appearance::Colors, composer_plugin::Plugin, scenario_content::Skill, workspace::Workspace,
};
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{h_flex, input::InlineToken, tooltip::Tooltip, Icon},
    *,
};
use serde::{Deserialize, Serialize};

const PREFIX: &str = "composer-skill:";

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct LocalSkill {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

impl LocalSkill {
    pub(crate) fn read(token: &InlineToken) -> Option<Self> {
        serde_json::from_str(token.id().strip_prefix(PREFIX)?).ok()
    }
    pub(crate) fn token(&self, agent: &str) -> Result<InlineToken, String> {
        let id = serde_json::to_string(self).map_err(|e| e.to_string())?;
        let prefix = if agent == "codex" { "$" } else { "/" };
        Ok(
            InlineToken::new(format!("{PREFIX}{id}"), format!("{prefix}{}", self.id))
                .with_label(self.label.clone()),
        )
    }
}

pub(crate) fn source(token: &InlineToken) -> Option<(String, IconName)> {
    if token.id().starts_with("composer-task:") {return Some((token.label().to_string(), IconName::Workflow));}
    if let Some(selection) = crate::knowledge_data::Selection::read(token) {
        return Some((selection.label(), IconName::BookOpen));
    }
    if let Some(plugin) = Plugin::read(token) {
        return Some((plugin.label, IconName::Boxes));
    }
    if let Some(skill) = LocalSkill::read(token) {
        return Some((skill.label, IconName::BookOpen));
    }
    Skill::from_token(token)
        .filter(|s| !s.hidden)
        .map(|s| (s.label, IconName::BookOpen))
}

impl Workspace {
    pub(super) fn composer_sources(&self, cx: &mut Context<Self>) -> AnyElement {
        let tokens: Vec<_> = self
            .draft
            .read(cx)
            .tokens()
            .iter()
            .filter(|s|crate::composer_task::Mode::token(s.token()).is_none())
            .filter_map(|s| source(s.token()).map(|entry| (s.token().id().to_string(), entry)))
            .collect();
        if tokens.is_empty() {
            return div().into_any_element();
        }
        let mut row = h_flex()
            .flex_wrap()
            .gap(rems(0.375))
            .min_w_0()
            .px_3()
            .pt_2()
            .pb_0p5();
        for (index, (id, (label, icon))) in tokens.into_iter().enumerate() {
            row = row.child(self.composer_source_chip((index, id, label, icon), cx));
        }
        div()
            .id("composer-sources")
            .max_h(rems(5.))
            .overflow_y_scroll()
            .child(row)
            .into_any_element()
    }

    fn composer_source_chip(
        &self,
        (index, id, label, icon): (usize, String, String, IconName),
        cx: &Context<Self>,
    ) -> Div {
        if id.starts_with(crate::knowledge_data::TOKEN_PREFIX) {
            return self.knowledge_chip(id, label, cx);
        }
        let c = Colors::get(cx);
        h_flex()
            .h(rems(1.75))
            .max_w_full()
            .min_w_0()
            .rounded(rems(0.5))
            .border_1()
            .border_color(c.border.opacity(0.7))
            .bg(c.muted.opacity(0.45))
            .text_color(c.foreground.opacity(0.9))
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .child(self.composer_source_label((index, &id, &label, icon), cx))
            .child(
                Button::new(("remove-composer-source", index))
                    .size(rems(1.5))
                    .mr(rems(0.125))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(rems(0.25))
                    .accessibility_label(format!("移除{label}"))
                    .hover(move |s| s.bg(c.muted).text_color(c.foreground))
                    .child(Icon::from(IconName::X).size(rems(0.75)))
                    .on_click(cx.listener(move |s, _, w, cx| s.remove_composer_source(&id, w, cx))),
            )
    }

    pub(crate) fn remove_composer_source(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        let content = self.draft.read(cx).content();
        let Some(span) = content.tokens().iter().find(|s| s.token().id() == id) else {
            return;
        };
        let mut range = span.range();
        if !id.starts_with(crate::knowledge_data::TOKEN_PREFIX) && content.text()[range.end..].starts_with(' ') {
            range.end += 1;
        }
        self.draft.update(cx, |input, cx| {
            input.focus(w, cx);
            input.set_selected_range(range, cx);
            input.replace("", w, cx);
        });
        cx.notify();
    }

    fn composer_source_label(
        &self,
        (index, id, label, icon): (usize, &str, &str, IconName),
        cx: &Context<Self>,
    ) -> AnyElement {
        let plugin = id.strip_prefix(crate::composer_plugin::PREFIX)
            .and_then(|value| serde_json::from_str::<Plugin>(value).ok());
        let glyph = crate::plugin_presentation::icon(plugin.as_ref().map(|p|p.plugin_slug.as_str()),icon,px(16.),cx);
        let label = crate::plugin_presentation::label(plugin.as_ref().map(|p| p.plugin_slug.as_str()), label, cx);
        let content = source_label(index, label, glyph);
        if !plugin.as_ref().is_some_and(|p| !p.app_key.trim().is_empty()) {
            return content.into_any_element();
        }
        let id = id.to_owned();
        let c = Colors::get(cx);
        Button::new(("open-composer-plugin", index))
            .h_full().min_w_0().max_w_full().flex().items_center()
            .rounded_l(rems(0.375))
            .accessibility_label(format!("打开{label}插件界面"))
            .hover(move |s| s.bg(c.muted))
            .child(content)
            .on_click(cx.listener(move |s, _, w, cx| s.open_composer_plugin(&id, w, cx)))
            .into_any_element()
    }
}

fn source_label(index: usize, label: &str, icon: AnyElement) -> impl IntoElement {
    let name = label.to_owned();
    h_flex()
        .id(("composer-source", index))
        .px_2()
        .gap(rems(0.375))
        .min_w_0()
        .child(icon)
        .child(div().max_w(rems(6.)).truncate().child(label.to_owned()))
        .tooltip(move |w, cx| Tooltip::new(name.clone()).build(w, cx))
}
