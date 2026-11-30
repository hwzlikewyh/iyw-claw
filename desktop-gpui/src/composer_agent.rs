use crate::{appearance::Colors, workspace::Workspace};
use gpui_kit::{base::Button, component::h_flex, prelude::FluentBuilder, *};

impl Workspace {
    pub(crate) fn agent_picker(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let ordered = self.agents.iter().filter(|a| a.agent_type == "codex")
            .chain(self.agents.iter().filter(|a| a.agent_type != "codex"));
        let list = ordered.enumerate().map(|(index, agent)| {
            let id = agent.agent_type.clone();
            let selected = self.agent == id;
            Button::new(("agent", index))
                .h(rems(1.75))
                .px_3()
                .flex()
                .items_center()
                .rounded(rems(0.375))
                .text_size(rems(0.8125))
                .disabled(!agent.enabled || self.busy || self.pending)
                .accessibility_label(agent.name.clone())
                .selected(selected)
                .text_color(if selected { c.foreground } else { c.muted_fg })
                .when(selected, |b| b.bg(c.background))
                .hover(move |b| b.text_color(c.foreground))
                .child(agent.name.clone())
                .on_click(cx.listener(move |s, _, w, cx| s.select_composer_agent(&id, w, cx)))
        });
        h_flex().child(
            h_flex()
                .p(rems(0.125))
                .flex_wrap()
                .rounded(rems(0.625))
                .bg(if c.dark {
                    c.muted
                } else {
                    rgb(0xf8fafc).into()
                })
                .children(list),
        )
    }
    fn select_composer_agent(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.pending {
            return;
        }
        if self
            .selected
            .as_ref()
            .is_some_and(|session| session.agent_type != id)
        {
            if !self.register_tab(None, cx) {
                return;
            }
            self.restore_draft(w, cx);
        }
        self.agent = id.to_owned();
        self.load_models(false, cx);
        self.picking_agent = false;
        cx.notify();
    }
}
