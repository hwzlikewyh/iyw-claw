use crate::{appearance::Colors, motion::DialogLayout, workspace::Workspace};
use gpui_kit::{
    base::Button,
    component::{v_flex, ActiveTheme},
    prelude::FluentBuilder,
    *,
};
use std::rc::Rc;
#[path = "conversation_directory.rs"]
mod directory;
#[path = "conversation_tool_surface.rs"]
mod surface;
#[path = "conversation_plugin_editor.rs"]
mod editor;
pub(crate) use surface::{DraftDirectory, ToolSurface};

gpui_kit::actions!(conversation_tools, [ToggleAuxPanel]);

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Tool {
    Workspace,
    Artifacts,
    Auxiliary,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Self::Workspace => "工作区文件",
            Self::Artifacts => "成果",
            Self::Auxiliary => "辅助面板",
        }
    }
    fn section(self) -> &'static str {
        match self {
            Self::Workspace => "directory",
            Self::Artifacts => "artifacts",
            Self::Auxiliary => "auxiliary",
        }
    }
}

impl Workspace {
    pub(crate) fn conversation_tool_chips(&self, cx: &Context<Self>) -> Div {
        v_flex()
            .absolute()
            .left_0()
            .top_4()
            .gap_2()
            .items_start()
            .when(self.project.is_some(), |v| {
                v.child(self.tool_chip(Tool::Workspace, cx))
            })
            .child(self.tool_chip(Tool::Artifacts, cx))
    }
    fn tool_chip(&self, tool: Tool, cx: &Context<Self>) -> Button {
        let label = tool.name();
        let c = Colors::get(cx);
        let data: &'static [u8] = match tool {
            Tool::Workspace => include_bytes!("../assets/chat/FolderTree.svg"),
            _ => include_bytes!("../assets/chat/PackageOpen.svg"),
        };
        Button::new(label)
            .accessibility_label(label)
            .group("overlay-chip")
            .flex()
            .items_center()
            .h(rems(2.))
            .rounded_r_full()
            .border_y_1()
            .border_r_1()
            .border_color(c.border)
            .bg(cx.theme().secondary)
            .opacity(0.6)
            .shadow_md()
            .cursor_pointer()
            .hover(|s| s.opacity(1.))
            .in_focus(|s| s.opacity(1.))
            .child(
                div()
                    .size(rems(2.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(crate::sidebar_controls::icon(data, 18.)),
            )
            .when(self.hovered_tool == Some(tool), |button| {
                button.child(
                    div()
                        .flex()
                        .items_center()
                        .pr_3()
                        .text_sm()
                        .child(label)
                        .child(crate::sidebar_controls::icon(
                            include_bytes!("../assets/dialog/ChevronRight.svg"),
                            14.,
                        )),
                )
            })
            .on_hover(cx.listener(move |s, over: &bool, _, cx| {
                let selected = if *over {
                    Some(tool)
                } else {
                    s.hovered_tool.filter(|t| *t != tool)
                };
                if s.hovered_tool != selected {
                    s.hovered_tool = selected;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |s, _, w, cx| s.open_conversation_tool(tool, w, cx)))
    }
    fn open_conversation_tool(&mut self, tool: Tool, w: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_count > 0 {
            return;
        }
        if tool == Tool::Workspace {
            self.open_workspace_directory(w, cx);
            return;
        }
        let surface = self.tool_surface(tool, cx);
        let body = surface.clone();
        let modal = self.open_native_dialog(
            (
                DialogLayout::ConversationTools,
                tool.name(),
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(|_| true),
            ),
            w,
            cx,
        );
        surface.update(cx, |s, cx| {
            s.modal = Some(modal.downgrade());
            s.load(w, cx);
        });
    }
    fn tool_scope(&self) -> (Option<i32>, Option<i32>) {
        let folder = self
            .project
            .as_ref()
            .filter(|_| self.selected.is_some() || !self.home.independent)
            .map(|p| p.id);
        let session = self.selected.as_ref().map(|s| s.id);
        (folder, session)
    }
    fn tool_surface(&self, tool: Tool, cx: &mut Context<Self>) -> Entity<ToolSurface> {
        let (folder, session) = self.tool_scope();
        let agent = self
            .selected
            .as_ref()
            .map_or(self.agent.as_str(), |s| &s.agent_type);
        let owner = cx.weak_entity();
        cx.new(|_| {
            ToolSurface::new(
                tool,
                (folder, session, agent),
                (self.api.clone(), owner, self.epoch),
            )
        })
    }
    pub(crate) fn toggle_aux(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_count > 0 {
            return;
        }
        if self.preview.as_ref().is_some_and(|p| p.panel().is_some()) {
            self.preview.take();
            cx.notify();
            return;
        }
        self.auxiliary_open = !self.auxiliary_open;
        if let Some(surface) = &self.auxiliary {
            surface.update(cx, |s, cx| s.set_open(self.auxiliary_open, cx));
        }
        self.sync_aux_scope(w, cx);
        cx.notify();
    }
    pub(crate) fn sync_aux_scope(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self
            .auxiliary
            .as_ref()
            .is_some_and(|panel| !panel.read(cx).matches(self))
        {
            if let Some(surface) = &self.auxiliary {
                surface.update(cx, |s, cx| s.set_visible(false, cx));
            }
            self.auxiliary.take();
        }
        if self.auxiliary_open && self.auxiliary.is_none() {
            let surface = self.tool_surface(Tool::Auxiliary, cx);
            surface.update(cx, |s, cx| {
                s.set_visible(self.dialog_count == 0, cx);
                s.load(w, cx);
            });
            self.auxiliary = Some(surface);
        }
    }
}
