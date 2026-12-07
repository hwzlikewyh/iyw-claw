use super::*;

impl ToolSurface {
    pub(crate) fn open_plugin(
        &mut self,
        plugin: crate::composer_plugin::Plugin,
        cx: &App,
    ) -> Result<(), String> {
        self.pending_plugin = Some(plugin);
        self.flush_plugin_open(cx)
    }

    pub(super) fn flush_plugin_open(&mut self, cx: &App) -> Result<(), String> {
        if !self.plugin_listener_ready {
            return Ok(());
        }
        let (Some(plugin), Some(web)) = (&self.pending_plugin, &self.web) else {
            return Ok(());
        };
        let detail = serde_json::json!({"view":self.key,"plugin":plugin});
        // 页面尚未完成 React 挂载时先暂存，监听器就绪后消费同一请求。
        web.read(cx).raw().evaluate_script(&format!(
            "window.__IYW_PLUGIN_OPEN__={detail};window.dispatchEvent(new Event('gpui-plugin-open'))"
        )).map_err(|error| error.to_string())?;
        eprintln!("已从输入框请求打开插件，plugin={}", plugin.plugin_slug);
        self.pending_plugin = None;
        Ok(())
    }

    pub(super) fn handle(&mut self, event: PanelEvent, w: &mut Window, cx: &mut Context<Self>) {
        if let PanelEvent::PluginRail { tabs } = event {
            if self.tool == Tool::Auxiliary && self.rail_tabs != tabs {
                self.rail_tabs = tabs;
                if let Some(owner) = self.owner.upgrade() {
                    owner.update(cx, |_, cx| cx.notify());
                }
            }
            return;
        }
        if matches!(event, PanelEvent::PluginOpenReady) {
            self.plugin_listener_ready = true;
            self.flush_promotion(cx);
            self.flush_terminal(cx);
            self.flush_file(cx);
            if let Err(error) = self.flush_plugin_open(cx) {
                eprintln!("插件打开监听器就绪后分发失败：{error}");
            }
            return;
        }
        if let PanelEvent::CancelPluginWindow { request } = event {
            plugin_window::cancel(&self.owner, &request, cx);
            return;
        }
        if let PanelEvent::DraftDirectory { request } = event {
            self.reply_draft_directory(&request, cx);
            return;
        }
        if !self.visible
            || self
                .modal
                .as_ref()
                .is_some_and(|m| m.upgrade().is_none_or(|m| m.read(cx).is_closing()))
        {
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let workspace = owner.read(cx);
        if !self.matches(workspace) {
            return;
        }
        self.handle_plugin_event((event, owner), w, cx);
    }

    fn handle_plugin_event(
        &mut self,
        (event, owner): (PanelEvent, Entity<Workspace>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let PanelEvent::OpenPluginWindow { input } = event {
            if self.tool == Tool::Auxiliary {
                plugin_window::open((cx.entity(), input), w, cx);
            }
            return;
        }
        if let PanelEvent::ExpandPlugin { expanded } = event {
            if self.tool == Tool::Auxiliary {
                self.expanded = expanded;
                owner.update(cx, |_, cx| cx.notify());
            }
            return;
        }
        if let PanelEvent::PrepareEditor { slug, version } = event {
            if self.tool == Tool::Auxiliary && self.scope.1.is_none() {
                owner.update(cx, |s, cx| s.prepare_plugin_editor((slug, version), w, cx));
            }
            return;
        }
        if let PanelEvent::ReadPluginModel {
            request,
            conversation,
        } = event
        {
            self.reply_plugin_model((&request, conversation), owner.read(cx), cx);
            return;
        }
        self.handle_workspace_event((event, owner), w, cx);
    }

    fn handle_workspace_event(
        &mut self,
        (event, owner): (PanelEvent, Entity<Workspace>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let PanelEvent::AddPlugin { plugin } = event {
            if let Err(message) = owner.update(cx, |s, cx| s.insert_plugin(plugin, w, cx)) {
                if let Some(web) = &self.web {
                    let detail = serde_json::json!({"message":message});
                    let _=web.read(cx).raw().evaluate_script(&format!("window.dispatchEvent(new CustomEvent('gpui-plugin-insert-error',{{detail:{detail}}}))"));
                }
            }
            return;
        }
        if matches!(event, PanelEvent::OpenBrowser) && self.tool == Tool::Auxiliary {
            self.set_open(false, cx);
            owner.update(cx, |s, cx| {
                s.auxiliary_open = false;
                if !s.browser.as_ref().is_some_and(|b| b.read(cx).opened()) {
                    s.toggle_browser(w, cx);
                }
                cx.notify();
            });
            return;
        }
        if let PanelEvent::Attach { path, directory } = event {
            let target = Path::new(&path);
            let Some(name) = target.file_name().filter(|_| target.is_absolute()) else {
                return;
            };
            let file = crate::attachment::Attachment {
                id: uuid::Uuid::new_v4().to_string(),
                name: name.to_string_lossy().into_owned(),
                source: path.clone(),
                path,
                directory,
                image: false,
            };
            owner.update(cx, |s, cx| s.insert_attachment(&file, w, cx));
        }
        self.close_surface(owner, w, cx);
    }

    fn close_surface(&mut self, owner: Entity<Workspace>, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = &self.modal {
            NativeDialog::dismiss(dialog, w, cx);
        } else {
            self.set_open(false, cx);
            owner.update(cx, |s, cx| {
                s.auxiliary_open = false;
                cx.notify();
            });
        }
    }
    fn reply_plugin_model(
        &self,
        (request, conversation): (&str, i64),
        workspace: &Workspace,
        cx: &App,
    ) {
        if self.tool != Tool::Auxiliary
            || !self
                .scope
                .1
                .map_or(conversation < 0, |id| i64::from(id) == conversation || (conversation < 0 && self.promotion.is_some()))
        {
            return;
        }
        let (Ok(request), Some(web)) = (uuid::Uuid::parse_str(request), &self.web) else {
            return;
        };
        let selection = workspace.selector_selection();
        let id = selection
            .values
            .get("model")
            .map(String::as_str)
            .unwrap_or_default();
        let name = workspace
            .controls
            .catalogs
            .get(&self.agent)
            .and_then(|catalog| catalog.models.iter().find(|model| model.id == id))
            .map_or(id, |model| model.name.as_str());
        let detail = serde_json::json!({ "agent": self.agent, "modelId": id, "modelName": name });
        let script = format!(
            "if(new URLSearchParams(location.search).get('view')==='{}')window.dispatchEvent(new CustomEvent('gpui-plugin-model-{request}',{{detail:{detail}}}))",
            self.key
        );
        if let Err(err) = web.read(cx).raw().evaluate_script(&script) {
            eprintln!("读取插件窗口模型时无法回复当前面板：{err}");
        }
    }
}
