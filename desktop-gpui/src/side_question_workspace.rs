use super::*;
use gpui_kit::component::{input::InputContent, tooltip::Tooltip, Icon};
use gpui_kit::{assets::IconName, base::Button};

#[derive(Default)]
pub(crate) struct SideQuestions {
    binding: Option<Binding>,
    panel: Option<Entity<SidePanel>>,
    open: bool,
    pub(crate) command: bool,
}

pub(crate) fn parse(text: &str) -> Option<&str> {
    let text = text.trim_start();
    let head = text.get(..4)?;
    let rest = &text[4..];
    (head.eq_ignore_ascii_case("/btw") && (rest.is_empty() || rest.starts_with(char::is_whitespace)))
        .then(|| rest.trim())
}

impl SideQuestions {
    pub(crate) fn reset(&mut self, cx: &mut App) {
        if let Some(panel) = self.panel.take() {
            panel.update(cx, |s, cx| s.abandon(cx));
        }
        self.open = false;
        self.binding = None;
    }
    pub(crate) fn sync(&mut self, snapshot: &Value, cx: &mut App) {
        let binding = match snapshot["status"].as_str() {
            Some("connected" | "prompting") => snapshot["connection_id"]
                .as_str()
                .zip(snapshot["external_id"].as_str().filter(|s| !s.is_empty()))
                .map(|(connection, session)| Binding {
                    connection: connection.into(),
                    session: session.into(),
                }),
            _ => None,
        };
        if self.binding != binding {
            self.reset(cx);
            self.binding = binding;
        }
    }
    pub(crate) fn visible_panel(&self) -> Option<Entity<SidePanel>> {
        self.panel.clone().filter(|_| self.open)
    }
}

impl Workspace {
    pub(crate) fn side_eligible(&self) -> bool {
        let agent = self.selected.as_ref().map_or(self.agent.as_str(), |s| s.agent_type.as_str());
        let owns_or_offline = self.connection.as_ref().is_none_or(|binding| {
            self.selected
                .as_ref()
                .zip(self.api.as_ref())
                .is_some_and(|(chat, api)| api.owns_connection(chat.id, binding))
        });
        matches!(agent, "codex" | "claude_code") && owns_or_offline
    }

    pub(crate) fn side_trigger(&self, cx: &mut Context<Self>) -> Button {
        let muted = crate::appearance::Colors::get(cx).muted;
        Button::new("open-side-question")
            .accessibility_label("顺便问")
            .aria_expanded(self.side.open)
            .flex()
            .items_center()
            .justify_center()
            .size(rems(2.))
            .rounded_full()
            .hover(move |b| b.bg(muted))
            .child(Icon::from(IconName::MessageCircleQuestionMark).size(rems(1.)))
            .tooltip(|w, cx| Tooltip::new("顺便问").build(w, cx))
            .on_click(cx.listener(|s, _, w, cx| {
                s.open_side(w, cx);
            }))
    }

    pub(crate) fn prepare_side_panel(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.side.binding.as_ref().is_some_and(|b| self.connection.as_ref() != Some(&b.connection))
            || (!self.side_eligible() && self.side.panel.is_some())
        {
            self.side.reset(cx);
        }
        if self.side_eligible() && self.side.binding.is_some() && self.side.panel.is_none() {
            self.side_panel(w, cx);
        }
    }

    fn side_panel(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Entity<SidePanel> {
        match self.side.panel.clone() {
            Some(panel) => panel,
            None => {
                let owner = cx.weak_entity();
                let binding =
                    self.side.binding.clone().filter(|b| Some(&b.connection) == self.connection.as_ref());
                let panel = cx.new(|cx| SidePanel::new(owner, self.api.clone(), binding, w, cx));
                self.side.panel = Some(panel.clone());
                panel
            }
        }
    }

    fn open_side(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Entity<SidePanel> {
        self.side.open = true;
        let panel = self.side_panel(w, cx);
        let input = panel.read(cx).input.clone();
        w.defer(cx, move |w, cx| input.update(cx, |q, cx| q.focus(w, cx)));
        cx.notify();
        panel
    }

    pub(crate) fn side_command(
        &mut self,
        content: &InputContent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // 来源标签可位于正文之前。识别用户看到的首段文字，并保留所有富文本引用。
        let text = crate::side_question::command_text(content);
        let Some(question) = parse(text) else { return false };
        if !content.tokens().is_empty() || self.uploading {
            self.status = "顺便问仅支持文字；原草稿和附件已保留。".into();
        } else if !self.side_eligible() {
            self.status = UNAVAILABLE.into();
        } else {
            let panel = self.open_side(w, cx);
            let result =
                if question.is_empty() { Ok(()) } else { panel.update(cx, |s, cx| s.ask(question, cx)) };
            match result {
                Ok(()) => {
                    self.draft.update(cx, |q, cx| q.set_value("", w, cx));
                    self.status.clear();
                }
                Err(reason) => self.status = reason,
            }
        }
        cx.notify();
        true
    }
}

impl SidePanel {
    pub(super) fn close(&self, w: &mut Window, cx: &mut Context<Self>) {
        let _ = self.owner.update(cx, |s, cx| {
            s.side.open = false;
            s.draft.update(cx, |q, cx| q.focus(w, cx));
            cx.notify();
        });
    }

    pub(super) fn append(&self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.history.get(index) else { return };
        let Answer::Completed(answer) = &entry.answer else { return };
        let reference = format!("侧问参考：\n问题：{}\n回答：{answer}", entry.question);
        let current = cx.entity_id();
        let _ = self.owner.update(cx, |s, cx| {
            if !s.side.panel.as_ref().is_some_and(|p| p.entity_id() == current) {
                return;
            }
            s.draft.update(cx, |q, cx| {
                let end = q.value().len();
                q.focus(w, cx);
                q.set_selected_range(end..end, cx);
                let space = if end == 0 { "" } else { "\n\n" };
                q.replace(format!("{space}{reference}"), w, cx);
            });
            cx.notify();
        });
    }
}
