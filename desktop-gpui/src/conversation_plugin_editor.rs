use super::*;
use crate::composer_plugin::Plugin;

impl Workspace {
    pub(crate) fn reopen_plugin_panel(
        &mut self,
        plugin: crate::composer_plugin::Plugin,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog_count > 0 || plugin.app_key.trim().is_empty() {
            return;
        }
        self.auxiliary_open = true;
        self.sync_aux_scope(w, cx);
        if self.selected.is_none() && plugin.app_key == "app-editor-open-editor" {
            self.prepare_editor_conversation(plugin, w, cx);
            return;
        }
        if let Some(panel) = &self.auxiliary {
            let result = panel.update(cx, |p, cx| {
                p.set_open(true, cx);
                p.open_plugin(plugin, cx)
            });
            if let Err(error) = result {
                eprintln!("输入框插件标签打开失败：{error}");
                self.status = format!("无法打开插件：{error}");
            }
        }
        cx.notify();
    }

    fn prepare_editor_conversation(
        &mut self,
        plugin: Plugin,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending || self.busy {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let scope = crate::composer_source_menu::Scope::of(self);
        let project = self.project.clone().filter(|_| scope.path.is_some());
        let directory = self
            .auxiliary
            .as_ref()
            .and_then(|p| p.read(cx).draft_directory.clone());
        self.pending = true;
        self.preparation = None;
        cx.spawn_in(w, async move |owner, cx| {
            let agent = scope.agent.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.require_account()?;
                    let path = directory.map(|d| d.resolve(&api)).transpose()?;
                    api.prepare_conversation((project, path), None, agent)
                })
                .await;
            let _ = owner.update_in(cx, |s, w, cx| {
                s.pending = false;
                if crate::composer_source_menu::Scope::of(s) != scope {
                    return;
                }
                match result {
                    Ok((folder, chat)) => {
                        s.bind_editor_conversation(folder, chat, cx);
                        s.reopen_plugin_panel(plugin, w, cx);
                    }
                    Err(error) => {
                        eprintln!("准备插件编辑会话失败：{error}");
                        s.status = format!("无法打开插件，草稿已保留：{error}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn bind_editor_conversation(
        &mut self,
        folder: crate::service::Project,
        chat: crate::service::Conversation,
        cx: &mut Context<Self>,
    ) {
        let selection = self.selector_selection();
        if let Some(panel) = &self.auxiliary {
            panel.update(cx, |p, cx| p.bind_draft(&folder, &chat, cx));
        }
        self.bind_tab(&folder, &chat);
        self.selected = Some(chat.clone());
        self.project = Some(folder);
        self.controls
            .selections
            .insert(self.selector_scope(), selection);
        if !self.sessions.iter().any(|s| s.id == chat.id) {
            self.sessions.insert(0, chat);
            self.tree.revision += 1;
        }
        self.rebuild_tree();
        self.reveal_tab(cx);
    }

    pub(super) fn prepare_plugin_editor(
        &mut self,
        editor: (String, String),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected.is_some() || !self.auxiliary_open || self.pending || self.busy {
            return;
        }
        let Some(api) = self.api.clone() else {
            return;
        };
        let epoch = self.epoch;
        cx.spawn_in(w, async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let plugins: Vec<Plugin> = api.call(
                        "plugin_app_catalog",
                        serde_json::json!({
                            "request": {"conversationId": null, "includePlugins": true}
                        }),
                    )?;
                    plugins
                        .into_iter()
                        .find(|p| p.plugin_slug == editor.0 && p.version == editor.1)
                        .ok_or_else(|| "插件版本已变化，请重新选择".to_owned())
                })
                .await;
            let _ = owner.update_in(cx, |s, w, cx| {
                if s.epoch == epoch && s.selected.is_none() {
                    if let Err(error) = result.and_then(|plugin| {
                        s.insert_plugin(plugin.clone(), w, cx)?;
                        s.reopen_plugin_panel(plugin, w, cx);
                        Ok(())
                    }) {
                        s.status = error;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }
}
