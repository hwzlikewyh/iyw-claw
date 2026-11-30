use super::*;
use crate::service::{Conversation, Project};

impl Workspace {
    pub(crate) fn reopen_plugin_panel(
        &mut self,
        plugin: crate::composer_plugin::Plugin,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog_count > 0 {
            return;
        }
        self.auxiliary_open = true;
        self.sync_aux_scope(w, cx);
        if let Some(panel) = &self.auxiliary {
            let result = panel.update(cx, |p, cx| {
                p.set_visible(true, cx);
                p.open_plugin(plugin, cx)
            });
            if let Err(error) = result {
                eprintln!("输入框插件标签打开失败：{error}");
                self.status = format!("无法打开插件：{error}");
            }
        }
        cx.notify();
    }

    pub(super) fn prepare_plugin_editor(
        &mut self,
        editor: (String, String),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending || self.busy || self.selected.is_some() || !self.auxiliary_open {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let project = self.project.clone().filter(|_| !self.home.independent);
        let scope = (self.epoch, self.tool_scope(), self.agent.clone());
        let agent = scope.2.clone();
        self.pending = true;
        cx.notify();
        cx.spawn_in(w, async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.require_account()?;
                    api.prepare_conversation((project, None), None, agent)
                })
                .await;
            let _ = owner.update_in(cx, |s, w, cx| {
                if s.epoch != scope.0 {
                    return;
                }
                s.pending = false;
                if s.tool_scope() == scope.1 && s.agent == scope.2 {
                    match result {
                        Ok(chat) => s.open_conversation_editor(chat, editor, w, cx),
                        Err(error) => s.status = format!("无法为编辑器创建会话：{error}"),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_conversation_editor(
        &mut self,
        (folder, chat): (Project, Conversation),
        editor: (String, String),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selection = self.selector_selection();
        self.bind_tab(&folder, &chat);
        self.selected = Some(chat);
        self.project = Some(folder);
        self.controls
            .selections
            .insert(self.selector_scope(), selection);
        self.refresh_sidebar(cx);
        self.reveal_tab(cx);
        if self.auxiliary_open {
            let panel = self.tool_surface(Tool::Auxiliary, cx);
            panel.update(cx, |p, cx| {
                p.resume_editor(&editor.0, &editor.1);
                p.set_visible(self.dialog_count == 0, cx);
                p.load(w, cx);
            });
            self.auxiliary = Some(panel);
        }
    }
}
